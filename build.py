#!/usr/bin/env python3
# -*- coding: utf-8 -*-

# Copyright 2025 The Helium Authors
# You can use, redistribute, and/or modify this source code under
# the terms of the GPL-3.0 license that can be found in the LICENSE file.

# Copyright (c) 2019 The ungoogled-chromium Authors. All rights reserved.
# Use of this source code is governed by a BSD-style license that can be
# found in the LICENSE file.
"""
Helium build script for Windows
"""

import argparse
import shutil
import subprocess
import time

from scripts import DOWNLOAD_CACHE, HELIUM_REPO, OUT_DIR, SOURCE_TREE, gn, remoteexec, source
from scripts.toolchain import make_tmp_paths
from _common import USE_REGISTRY, ExtractorEnum

# Patches added after an earlier CI checkpoint that must also be applied when
# resuming from a cached Chromium build tree.
_RESUMED_INCREMENTAL_PATCHES = [
    'helium/ui/netto-native-assistant.patch',
]

# CI jobs on GitHub-hosted runners have a 3-hour timeout per stage.
# Stop compiling at 2.2 hours so the stage has plenty of time to zip and upload artifacts.
_CI_STAGE_SECONDS = 2.2 * 60 * 60


def parse_args():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        '--7z-path',
        dest='sevenz_path',
        default=USE_REGISTRY,
        help=('Command or path to 7-Zip\'s "7z" binary. If "_use_registry" is '
              'specified, determine the path from the registry. Default: %(default)s'))

    parser.add_argument(
        '--winrar-path',
        dest='winrar_path',
        default=USE_REGISTRY,
        help=('Command or path to WinRAR\'s "winrar.exe" binary. If "_use_registry" is '
              'specified, determine the path from the registry. Default: %(default)s'))

    parser.add_argument(
        '-j',
        type=int,
        dest='thread_count',
        help=('Number of CPU threads to use for compiling'))

    parser.add_argument(
        '--ci',
        type=int,
    )

    parser.add_argument(
        '--no-stage-timeout',
        action='store_true',
        help='Disable the 2.2-hour CI stage pause and compile straight through in one job',
    )

    parser.add_argument(
        '--arm',
        action='store_true'
    )

    sources = parser.add_mutually_exclusive_group()
    sources.add_argument(
        '--tarball', dest='tarball', action='store_true',
        help='Download prepared Chromium archives (default for x64)')
    sources.add_argument(
        '--clone', dest='tarball', action='store_false',
        help='Clone Chromium and prepare dependencies with gclient (default for ARM64)')
    parser.set_defaults(tarball=None)

    parser.add_argument(
        '--dev',
        action='store_true'
    )

    args = parser.parse_args()
    if args.tarball is None:
        args.tarball = not args.arm
    if args.tarball and args.arm:
        parser.error('the prepared Windows archive targets x64; use --clone for ARM64')

    return args


def prepare_source(args):
    SOURCE_TREE.mkdir(parents=True, exist_ok=True)
    DOWNLOAD_CACHE.mkdir(parents=True, exist_ok=True)
    make_tmp_paths()

    source.fetch(args.tarball, args.arm, {
        ExtractorEnum.SEVENZIP: args.sevenz_path,
        ExtractorEnum.WINRAR: args.winrar_path,
    })
    if args.ci and DOWNLOAD_CACHE.exists():
        shutil.rmtree(DOWNLOAD_CACHE, ignore_errors=True)
    source.prune()

    if args.dev:
        # quilt doesn't place the files in helium-chromium/chromium.
        # Copy them: links need Developer Mode or an elevated shell.
        source.mount(symlink=False)
        print("Apply patches using quilt, then press Enter")
        input()
    else:
        source.apply_patches()

    # Remote Windows compiles use a separate Linux compiler on workers.
    # Apply its extraction patch before downloading, and substitute domains after.
    if remoteexec.enabled():
        remoteexec.fetch_linux_clang()

    if not args.dev:
        source.substitute()

    source.set_version()
    source.copy_resources()
    remoteexec.configure()


def main():
    """CLI Entrypoint"""
    args = parse_args()

    # In CI, later stages resume from the previous stage's build tree.
    need_gn_regen = False
    if not args.ci or not (SOURCE_TREE / 'BUILD.gn').exists():
        prepare_source(args)
    else:
        overlay_root = HELIUM_REPO / 'chromium'
        for src_file in overlay_root.rglob('*'):
            if not src_file.is_file():
                continue
            rel = src_file.relative_to(overlay_root)
            dst_file = SOURCE_TREE / rel
            new_bytes = src_file.read_bytes()
            if not dst_file.exists() or dst_file.read_bytes() != new_bytes:
                dst_file.parent.mkdir(parents=True, exist_ok=True)
                dst_file.write_bytes(new_bytes)
                print(f"Synced updated overlay file into resumed tree: {rel}")
                if rel.suffix in {'.gn', '.gni', '.grd', '.grdp', '.icon', '.mojom'}:
                    need_gn_regen = True

        # Apply any newly added Netto patches once into the resumed tree.
        patch_bin = SOURCE_TREE / 'third_party/git/usr/bin/patch.exe'
        ledger_path = SOURCE_TREE / '.netto_applied_patches'
        applied_set = set()
        if ledger_path.exists():
            applied_set = {
                line.strip()
                for line in ledger_path.read_text(encoding='utf-8').splitlines()
                if line.strip()
            }
        for rel_patch in _RESUMED_INCREMENTAL_PATCHES:
            if rel_patch in applied_set:
                continue
            patch_path = HELIUM_REPO / 'patches' / rel_patch
            if not patch_path.exists():
                continue
            print(f"Applying incremental patch into resumed tree: {rel_patch}")
            subprocess.run(
                [str(patch_bin), '-p1', '--batch', '--forward', '--no-backup-if-mismatch', '-i', str(patch_path)],
                cwd=SOURCE_TREE,
                check=True,
            )
            applied_set.add(rel_patch)
            ledger_path.write_text('\n'.join(sorted(applied_set)) + '\n', encoding='utf-8')
            need_gn_regen = True

    if not args.ci or not OUT_DIR.exists():
        gn.write_args(args.arm, args.dev)

    if not args.ci or not (OUT_DIR / 'build.ninja').exists() or need_gn_regen:
        gn.gen()

    timeout = None
    if args.ci and not args.no_stage_timeout:
        timeout = int(_CI_STAGE_SECONDS - (int(time.time()) - args.ci))
        print(f"{timeout} seconds left for build")
    elif args.ci and args.no_stage_timeout:
        print("Single-stage CI mode: stage pause disabled, compiling straight through")

    gn.autoninja(gn.RELEASE_TARGETS, args.thread_count, timeout)


if __name__ == '__main__':
    main()
