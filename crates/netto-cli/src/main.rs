use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use image::imageops::{FilterType, overlay};
use image::{DynamicImage, GenericImageView, ImageFormat, Rgba, RgbaImage};
use std::fs;
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command as ProcessCommand, Stdio};
use std::time::Duration;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const DETACHED_PROCESS: u32 = 0x0000_0008;

#[derive(Parser)]
#[command(name = "netto-cli", version, about = "Netto Helium-fork branding, verification, and Rust core CLI")]
struct Cli {
    /// Repository root directory
    #[arg(long, default_value = ".")]
    root: PathBuf,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Generate all Chromium/Helium branding icons and vectors from assets/netto-logo.png
    Brand,
    /// Validate patch series, OLED tokens, Netto rebranding, privacy stripping, and onboarding assets
    Verify,
    /// Test Netto's native Rust bang router
    Bang { query: Vec<String> },
    /// Test Netto's native Rust tracking-parameter stripper
    CleanUrl { url: String },
    /// Ensure netto-agent (ACP + CDP) is running silently and launch Netto browser
    Launch {
        /// Optional path to Netto chrome.exe (auto-detected under %LOCALAPPDATA%\Netto\portable)
        #[arg(long)]
        browser: Option<PathBuf>,
        /// Optional path to netto-agent.exe
        #[arg(long)]
        agent: Option<PathBuf>,
        /// Optional user-data-dir (defaults to %LOCALAPPDATA%\Netto\netto-profile)
        #[arg(long)]
        profile: Option<PathBuf>,
        /// Chromium remote debugging port
        #[arg(long, default_value_t = 9222)]
        cdp_port: u16,
        /// Local netto-agent HTTP/ACP port
        #[arg(long, default_value_t = 47910)]
        agent_port: u16,
        /// Optional URLs or extra Chromium arguments to open
        #[arg(trailing_var_arg = true)]
        extra_args: Vec<String>,
    },
}

const NETTO_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" fill="none">
  <defs>
    <linearGradient id="nettoGrad" x1="0" y1="0" x2="64" y2="64" gradientUnits="userSpaceOnUse">
      <stop offset="0%" stop-color="#4F63FF"/>
      <stop offset="100%" stop-color="#1E288A"/>
    </linearGradient>
  </defs>
  <rect width="64" height="64" rx="16" fill="url(#nettoGrad)"/>
  <path d="M11 49C16 45 20 38 20 31C20 28 19 25 18 23C21 17 27 12 33 10C29 14 27 18 28 21C29 24 34 24 41 23C47 22 52 22 54 25C56 29 53 38 44 52C44 43 44 36 42 33C40 31 35 33 30 40C26 45 23 50 22 52C17 53 13 51 11 49Z" fill="#07091A"/>
</svg>
"##;

const NETTO_ICON_MONO: &str = r##"// Copyright 2026 Netto Authors
// Styled geometric N emblem matching Netto's app mark for Chromium vector icons.

CANVAS_DIMENSIONS, 56,
FILL_RULE_NONZERO,
MOVE_TO, 10, 44,
CUBIC_TO, 15, 40, 18, 33, 18, 27,
CUBIC_TO, 18, 24, 17, 21, 16, 19,
CUBIC_TO, 19, 13, 25, 9, 31, 7,
CUBIC_TO, 27, 11, 25, 15, 26, 18,
CUBIC_TO, 27, 21, 32, 21, 38, 20,
CUBIC_TO, 44, 19, 48, 20, 49, 23,
CUBIC_TO, 51, 27, 48, 36, 40, 48,
CUBIC_TO, 40, 39, 40, 33, 38, 30,
CUBIC_TO, 36, 28, 32, 30, 27, 36,
CUBIC_TO, 24, 41, 21, 45, 20, 47,
CUBIC_TO, 15, 48, 12, 46, 10, 44,
CLOSE
"##;

const NETTO_ICON_COLOR: &str = r##"// Copyright 2026 Netto Authors
// Full-color Netto rounded mark for Chromium vector icon surfaces.

CANVAS_DIMENSIONS, 56,
PATH_COLOR_ARGB, 0xFF, 0x3B, 0x4F, 0xE4,
ROUND_RECT, 2, 2, 52, 52, 13,
NEW_PATH,
PATH_COLOR_ARGB, 0xFF, 0x07, 0x09, 0x1A,
FILL_RULE_NONZERO,
MOVE_TO, 10, 44,
CUBIC_TO, 15, 40, 18, 33, 18, 27,
CUBIC_TO, 18, 24, 17, 21, 16, 19,
CUBIC_TO, 19, 13, 25, 9, 31, 7,
CUBIC_TO, 27, 11, 25, 15, 26, 18,
CUBIC_TO, 27, 21, 32, 21, 38, 20,
CUBIC_TO, 44, 19, 48, 20, 49, 23,
CUBIC_TO, 51, 27, 48, 36, 40, 48,
CUBIC_TO, 40, 39, 40, 33, 38, 30,
CUBIC_TO, 36, 28, 32, 30, 27, 36,
CUBIC_TO, 24, 41, 21, 45, 20, 47,
CUBIC_TO, 15, 48, 12, 46, 10, 44,
CLOSE
"##;

fn save_png(img: &RgbaImage, path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    DynamicImage::ImageRgba8(img.clone())
        .save_with_format(path, ImageFormat::Png)
        .with_context(|| format!("Failed saving {}", path.display()))
}

fn make_banner(icon: &DynamicImage, width: u32, height: u32) -> RgbaImage {
    let mut canvas = RgbaImage::from_pixel(width, height, Rgba([0, 0, 0, 0]));
    let mark = icon.resize_exact(height, height, FilterType::Lanczos3).to_rgba8();
    overlay(&mut canvas, &mark, 0, 0);
    canvas
}

fn make_document_icon(icon: &DynamicImage, size: u32) -> RgbaImage {
    let mut canvas = RgbaImage::from_pixel(size, size, Rgba([0, 0, 0, 0]));
    let pad_x = size / 8;
    let pad_y = size / 14;
    let bg = Rgba([0x0A, 0x0B, 0x10, 0xFF]);
    let border = Rgba([0x2B, 0x2F, 0x44, 0xFF]);

    for y in pad_y..(size - pad_y) {
        for x in pad_x..(size - pad_x) {
            let is_edge = x < pad_x + 4
                || x >= size - pad_x - 4
                || y < pad_y + 4
                || y >= size - pad_y - 4;
            canvas.put_pixel(x, y, if is_edge { border } else { bg });
        }
    }

    let badge_size = size / 2;
    let badge = icon.resize_exact(badge_size, badge_size, FilterType::Lanczos3).to_rgba8();
    let ox = ((size - badge_size) / 2) as i64;
    let oy = ((size - badge_size) / 2) as i64;
    overlay(&mut canvas, &badge, ox, oy);
    canvas
}

fn make_mono_icon(icon: &DynamicImage, size: u32) -> RgbaImage {
    let resized = icon.resize_exact(size, size, FilterType::Lanczos3).to_rgba8();
    let mut out = RgbaImage::new(size, size);
    for (x, y, px) in resized.enumerate_pixels() {
        let luma = ((px[0] as u32 * 77 + px[1] as u32 * 150 + px[2] as u32 * 29) >> 8) as u8;
        let alpha = px[3];
        // Brighten cobalt tones into crisp light mono while preserving dark glyph cutout
        let shade = if luma < 75 { 0x18 } else { 0xF3 };
        out.put_pixel(x, y, Rgba([shade, shade, shade, alpha]));
    }
    out
}

fn run_brand(root: &Path) -> Result<()> {
    let master_path = root.join("assets").join("netto-logo.png");
    let master = image::open(&master_path)
        .with_context(|| format!("Missing master Netto logo at {}", master_path.display()))?;

    let branding_dir = root.join("helium-chromium").join("resources").join("branding");
    let raw_1024 = master.resize_exact(1024, 1024, FilterType::Lanczos3).to_rgba8();
    save_png(&raw_1024, &branding_dir.join("app_icon").join("raw.png"))?;

    let file_512 = make_document_icon(&master, 512);
    save_png(&file_512, &branding_dir.join("app_icon").join("file.png"))?;

    let banner_100 = make_banner(&master, 140, 32);
    let banner_200 = make_banner(&master, 280, 64);
    save_png(&banner_100, &branding_dir.join("product_logo.png"))?;
    save_png(&banner_200, &branding_dir.join("product_logo_200.png"))?;
    save_png(&banner_100, &branding_dir.join("product_logo_white.png"))?;
    save_png(&banner_200, &branding_dir.join("product_logo_white_200.png"))?;

    let mono_22 = make_mono_icon(&master, 22);
    save_png(&mono_22, &branding_dir.join("product_logo_22_mono.png"))?;

    fs::write(branding_dir.join("product_logo.svg"), NETTO_SVG)?;
    fs::write(branding_dir.join("product_logo.icon"), NETTO_ICON_MONO)?;
    fs::write(branding_dir.join("product_logo_color.icon"), NETTO_ICON_COLOR)?;

    // Also sync resized crisp 256x256 logo into our local OLED onboarding bundle
    let onboarding_logo = root
        .join("helium-chromium")
        .join("chromium")
        .join("components")
        .join("helium_onboarding")
        .join("dist")
        .join("netto-logo.png");
    let logo_256 = master.resize_exact(256, 256, FilterType::Lanczos3).to_rgba8();
    save_png(&logo_256, &onboarding_logo)?;

    // Also sync Side Panel extension icons (16, 48, 128)
    let panel_icons = root.join("sidepanel").join("icons");
    for sz in [16u32, 48, 128] {
        let icon_img = master.resize_exact(sz, sz, FilterType::Lanczos3).to_rgba8();
        save_png(&icon_img, &panel_icons.join(format!("icon-{sz}.png")))?;
    }

    println!("Generated all Netto Chromium/Windows branding assets from {}", master_path.display());
    Ok(())
}

fn check_series(patches_dir: &Path) -> Result<usize> {
    let series_path = patches_dir.join("series");
    let content = fs::read_to_string(&series_path)
        .with_context(|| format!("Missing patch series: {}", series_path.display()))?;

    let mut count = 0usize;
    for (idx, raw_line) in content.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let patch_path = patches_dir.join(line);
        if !patch_path.exists() {
            bail!("Series {}:{} references missing patch {}", series_path.display(), idx + 1, line);
        }
        let text = fs::read_to_string(&patch_path)
            .with_context(|| format!("Cannot read patch {}", patch_path.display()))?;
        if !text.contains("--- ") || !text.contains("+++ ") {
            bail!("Patch {} lacks unified diff headers (--- / +++)", patch_path.display());
        }
        count += 1;
    }
    Ok(count)
}

fn check_png_dims(path: &Path, expected_w: u32, expected_h: u32) -> Result<()> {
    let img = image::open(path).with_context(|| format!("Missing or invalid PNG: {}", path.display()))?;
    let (w, h) = img.dimensions();
    if w != expected_w || h != expected_h {
        bail!("{} is {}x{}, expected {}x{}", path.display(), w, h, expected_w, expected_h);
    }
    Ok(())
}

fn run_verify(root: &Path) -> Result<()> {
    let hc = root.join("helium-chromium");

    // 1. Validate every patch in shared + Windows patch series
    let shared_count = check_series(&hc.join("patches"))?;
    let win_count = check_series(&root.join("patches"))?;

    // 2. Verify OLED color scheme patch
    let scheme = fs::read_to_string(hc.join("patches/helium/ui/helium-color-scheme.patch"))?;
    if !scheme.contains("kColorRefNeutral6] = {SkColorSetRGB(0x00, 0x00, 0x00)}") {
        bail!("helium-color-scheme.patch is missing OLED #000000 neutral ramp");
    }

    // 3. Verify default layout is vertical
    let layout_core = fs::read_to_string(hc.join("patches/helium/ui/layout/core.patch"))?;
    if !layout_core.contains("HeliumLayoutType::kVertical") {
        bail!("layout/core.patch does not default to kVertical");
    }

    // 4. Verify Netto branding & protocol
    let name_sub = fs::read_to_string(hc.join("utils/name_substitution_utils.py"))?;
    if !name_sub.contains("netto://") || !name_sub.contains("r'Netto'") {
        bail!("name_substitution_utils.py not rebranded to Netto / netto://");
    }
    let proto = fs::read_to_string(hc.join("patches/helium/core/override-chrome-protocol.patch"))?;
    if !proto.contains("kHeliumUIScheme[] = \"netto\"") {
        bail!("override-chrome-protocol.patch does not register netto://");
    }
    let win_brand = fs::read_to_string(hc.join("patches/helium/windows/change-branding.patch"))?;
    if !win_brand.contains("L\"Netto\"") {
        bail!("windows/change-branding.patch not rebranded to Netto");
    }

    // 5. Verify Helium cloud endpoints are stripped / disabled by default
    let services = fs::read_to_string(hc.join("chromium/components/helium_services/helium_services_helpers.cc"))?;
    if services.contains("updates.helium.computer") || services.contains("components.helium.computer") {
        bail!("helium_services_helpers.cc still contains live helium.computer URLs");
    }
    let deps_ini = fs::read_to_string(hc.join("deps.ini"))?;
    if deps_ini.contains("helium-onboarding") {
        bail!("deps.ini still downloads upstream helium-onboarding tarball");
    }

    // 6. Verify OLED local onboarding drop-in exists and has zero "Welcome to Helium"
    let onboard_dir = hc.join("chromium/components/helium_onboarding");
    for req in ["BUILD.gn", "helium_onboarding_strings.grdp", "dist/index.html", "dist/netto-logo.png"] {
        if !onboard_dir.join(req).exists() {
            bail!("Missing onboarding file: {}", onboard_dir.join(req).display());
        }
    }
    let onboard_html = fs::read_to_string(onboard_dir.join("dist/index.html"))?;
    if onboard_html.to_ascii_lowercase().contains("welcome to helium") {
        bail!("Onboarding HTML still mentions Welcome to Helium");
    }

    // 7. Verify branding PNGs exist with exact Chromium dimensions
    let b = hc.join("resources/branding");
    check_png_dims(&b.join("app_icon/raw.png"), 1024, 1024)?;
    check_png_dims(&b.join("app_icon/file.png"), 512, 512)?;
    check_png_dims(&b.join("product_logo.png"), 140, 32)?;
    check_png_dims(&b.join("product_logo_200.png"), 280, 64)?;
    check_png_dims(&b.join("product_logo_white.png"), 140, 32)?;
    check_png_dims(&b.join("product_logo_white_200.png"), 280, 64)?;
    check_png_dims(&b.join("product_logo_22_mono.png"), 22, 22)?;

    // 8. Verify native built-in Netto Assistant WebUI, vector icon, and C++ patch
    let assistant_dir = hc.join("chromium/components/netto_assistant");
    for req in ["BUILD.gn", "util/generate_grd.py", "dist/index.html", "dist/panel.css", "dist/panel.js"] {
        if !assistant_dir.join(req).exists() {
            bail!("Missing native assistant file: {}", assistant_dir.join(req).display());
        }
    }
    for req in [
        "chromium/chrome/app/vector_icons/netto_assistant.icon",
        "chromium/chrome/browser/ui/webui/side_panel/netto_assistant/netto_assistant_ui.cc",
        "chromium/chrome/browser/ui/views/side_panel/netto_assistant/netto_assistant_side_panel_coordinator.cc",
        "patches/helium/ui/netto-native-assistant.patch",
    ] {
        if !hc.join(req).exists() {
            bail!("Missing native Chromium assistant integration: {}", hc.join(req).display());
        }
    }

    println!(
        "OK: verified {shared_count} shared patches + {win_count} Windows patches, OLED palette, Netto branding, stripped Helium cloud URLs, local OLED onboarding, native built-in Assistant, and all 7 branding PNGs."
    );
    Ok(())
}

fn find_local_app_data() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

fn detect_netto_browser() -> Option<PathBuf> {
    let base = find_local_app_data()?.join("Netto").join("portable");
    if let Ok(entries) = fs::read_dir(&base) {
        let mut candidates: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path().join("chrome.exe"))
            .filter(|p| p.is_file())
            .collect();
        candidates.sort();
        if let Some(latest) = candidates.pop() {
            return Some(latest);
        }
    }
    let installed = find_local_app_data()?
        .join("Netto")
        .join("Application")
        .join("chrome.exe");
    if installed.is_file() {
        return Some(installed);
    }
    None
}

fn detect_netto_agent(root: &Path) -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join(if cfg!(windows) { "netto-agent.exe" } else { "netto-agent" });
            if sibling.is_file() {
                return Some(sibling);
            }
        }
    }
    if let Some(la) = find_local_app_data() {
        let bin = la.join("Netto").join("bin").join("netto-agent.exe");
        if bin.is_file() {
            return Some(bin);
        }
    }
    let repo_bin = root.join("target").join("release").join("netto-agent.exe");
    if repo_bin.is_file() {
        return Some(repo_bin);
    }
    None
}

fn is_port_listening(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(120)).is_ok()
}

fn run_launch(
    root: &Path,
    browser: Option<PathBuf>,
    agent: Option<PathBuf>,
    profile: Option<PathBuf>,
    cdp_port: u16,
    agent_port: u16,
    extra_args: Vec<String>,
) -> Result<()> {
    let browser_exe = browser
        .or_else(detect_netto_browser)
        .ok_or_else(|| anyhow::anyhow!("Could not find Netto chrome.exe. Pass --browser <path>."))?;

    let profile_dir = profile.unwrap_or_else(|| {
        find_local_app_data()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Netto")
            .join("netto-profile")
    });
    fs::create_dir_all(&profile_dir)?;

    if !is_port_listening(agent_port) {
        if let Some(agent_exe) = agent.or_else(|| detect_netto_agent(root)) {
            let mut cmd = ProcessCommand::new(&agent_exe);
            cmd.arg("--cdp-port")
                .arg(cdp_port.to_string())
                .arg("serve")
                .arg("--port")
                .arg(agent_port.to_string())
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            #[cfg(windows)]
            {
                cmd.creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS);
            }
            cmd.spawn()
                .with_context(|| format!("Failed to start {}", agent_exe.display()))?;
            println!("Started netto-agent silently on 127.0.0.1:{agent_port}");
        } else {
            eprintln!("Warning: netto-agent binary not found; launching browser without ACP agent.");
        }
    } else {
        println!("netto-agent already running on 127.0.0.1:{agent_port}");
    }

    let mut chrome = ProcessCommand::new(&browser_exe);
    chrome
        .arg(format!("--remote-debugging-port={cdp_port}"))
        .arg(format!("--user-data-dir={}", profile_dir.display()))
        .arg("--no-first-run")
        .args(&extra_args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        chrome.creation_flags(DETACHED_PROCESS);
    }
    chrome
        .spawn()
        .with_context(|| format!("Failed to launch {}", browser_exe.display()))?;
    println!("Launched Netto from {}", browser_exe.display());
    Ok(())
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Brand => run_brand(&cli.root),
        Command::Verify => run_verify(&cli.root),
        Command::Bang { query } => {
            let joined = query.join(" ");
            match netto_core::resolve_bang(&joined) {
                Some(m) => println!("{} -> {}", m.name, m.url),
                None => println!("No bang match for: {joined}"),
            }
            Ok(())
        }
        Command::CleanUrl { url } => {
            println!("{}", netto_core::strip_tracking_params(&url));
            Ok(())
        }
        Command::Launch {
            browser,
            agent,
            profile,
            cdp_port,
            agent_port,
            extra_args,
        } => run_launch(
            &cli.root,
            browser,
            agent,
            profile,
            cdp_port,
            agent_port,
            extra_args,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_series_rejects_missing_and_invalid_patches() {
        let dir = std::env::temp_dir().join(format!("netto-cli-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        fs::write(dir.join("series"), "ok.patch\n").unwrap();
        fs::write(dir.join("ok.patch"), "--- a/x\n+++ b/x\n@@ -1 +1 @@\n-a\n+b\n").unwrap();
        assert_eq!(check_series(&dir).unwrap(), 1);

        fs::write(dir.join("series"), "missing.patch\n").unwrap();
        assert!(check_series(&dir).is_err());

        fs::write(dir.join("series"), "bad.patch\n").unwrap();
        fs::write(dir.join("bad.patch"), "not a diff\n").unwrap();
        assert!(check_series(&dir).is_err());

        let _ = fs::remove_dir_all(&dir);
    }
}
