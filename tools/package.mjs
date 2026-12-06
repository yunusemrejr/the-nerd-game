#!/usr/bin/env node
/**
 * Builds a release archive for The Nerd Game.
 *
 *   node tools/package.mjs --target x86_64-unknown-linux-gnu --version 0.1.0 --out dist
 *   node tools/package.mjs --target x86_64-unknown-linux-gnu --version 0.1.0 --out dist --dry-run
 *
 * Linux and macOS archives wrap everything in a top-level folder; the macOS
 * one contains a code-signed "The Nerd Game.app". The Windows archive holds
 * the executable, LICENSE and README.txt at the root.
 */

import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import process from 'node:process';

const ROOT = path.resolve(import.meta.dirname, '..');
const APP_ID = 'the-nerd-game';
const APP_NAME = 'The Nerd Game';
const BUNDLE_ID = 'io.github.yunusemrejr.thenerdgame';
const REPO_URL = 'https://github.com/yunusemrejr/the-nerd-game';
const LICENSE = path.join(ROOT, 'LICENSE');

const HOST_TRIPLES = new Map([
  ['linux-x64', 'x86_64-unknown-linux-gnu'],
  ['linux-arm64', 'aarch64-unknown-linux-gnu'],
  ['darwin-x64', 'x86_64-apple-darwin'],
  ['darwin-arm64', 'aarch64-apple-darwin'],
  ['win32-x64', 'x86_64-pc-windows-msvc'],
  ['win32-arm64', 'aarch64-pc-windows-msvc'],
]);

const VERSION_RE = /^\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?$/;

function fail(message) {
  console.error(`package: ${message}`);
  process.exit(1);
}

function usage() {
  return [
    'usage: node tools/package.mjs --target <triple> --version <x.y.z> --out <dir> [--bin <path>] [--dry-run]',
    '',
    'targets:',
    '  x86_64-unknown-linux-gnu     aarch64-unknown-linux-gnu',
    '  x86_64-pc-windows-msvc       aarch64-pc-windows-msvc',
    '  x86_64-apple-darwin          aarch64-apple-darwin',
  ].join('\n');
}

function parseArgs(argv) {
  const options = { out: 'dist', dryRun: false };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    switch (arg) {
      case '--dry-run':
        options.dryRun = true;
        break;
      case '--help':
      case '-h':
        console.log(usage());
        process.exit(0);
        break;
      case '--target':
      case '--version':
      case '--out':
      case '--bin': {
        const value = argv[i + 1];
        if (value === undefined || value.startsWith('--')) fail(`${arg} needs a value`);
        options[arg.slice(2)] = value;
        i += 1;
        break;
      }
      default:
        fail(`unknown argument "${arg}"\n${usage()}`);
    }
  }
  if (!options.target) fail(`--target is required\n${usage()}`);
  if (!options.version) fail(`--version is required\n${usage()}`);
  options.out = path.resolve(options.out);
  if (options.bin) options.bin = path.resolve(options.bin);
  return options;
}

function validate(options) {
  if (!/^[A-Za-z0-9_.-]+$/.test(options.target)) fail(`invalid --target "${options.target}"`);
  if (!VERSION_RE.test(options.version)) {
    fail(`invalid --version "${options.version}" (expected x.y.z, e.g. 0.1.0)`);
  }
}

function platformForTarget(target) {
  if (target.endsWith('-linux-gnu') || target.endsWith('-linux-musl')) return 'linux';
  if (target.endsWith('-apple-darwin')) return 'macos';
  if (target.endsWith('-windows-msvc') || target.endsWith('-windows-gnu')) return 'windows';
  return fail(`unsupported target "${target}"`);
}

function archForTarget(target) {
  if (target.startsWith('x86_64-')) return 'x86_64';
  if (target.startsWith('aarch64-') || target.startsWith('arm64-')) return 'aarch64';
  return fail(`unsupported architecture in target "${target}"`);
}

function xmlEscape(value) {
  return value
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;');
}

/** Finds the first present asset, checking assets/icons/ before assets/. */
function findAsset(...names) {
  for (const name of names) {
    for (const dir of ['assets/icons', 'assets']) {
      const file = path.join(ROOT, dir, name);
      if (fs.existsSync(file)) return file;
    }
  }
  return null;
}

function readmeFor(platform, version) {
  const run = {
    linux: `Run: ./${APP_ID}`,
    windows: `Run: ${APP_ID}.exe`,
    macos: `Run: open "${APP_NAME}.app"`,
  }[platform];
  return [
    run,
    'Linux needs WebKitGTK 4.1 and GTK 3: Debian/Ubuntu `sudo apt install libwebkit2gtk-4.1-0 libgtk-3-0`; Fedora `sudo dnf install webkit2gtk4.1 gtk3`.',
    `${APP_NAME} ${version} - MIT licensed - ${REPO_URL}`,
  ].join('\n') + '\n';
}

function desktopEntry() {
  return [
    '[Desktop Entry]',
    'Type=Application',
    'Name=The Nerd Game',
    'Comment=A 3D adventure where mathematics, physics and computer science are the world',
    `Exec=${APP_ID}`,
    `Icon=${APP_ID}`,
    'Terminal=false',
    'Categories=Game;Educational;',
    '',
  ].join('\n');
}

function infoPlist(version, hasIcon) {
  const bundleVersion = version.replace(/[-+].*$/, '') || '1';
  const lines = [
    '<?xml version="1.0" encoding="UTF-8"?>',
    '<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">',
    '<plist version="1.0">',
    '<dict>',
    '  <key>CFBundleIdentifier</key>',
    `  <string>${xmlEscape(BUNDLE_ID)}</string>`,
    '  <key>CFBundleName</key>',
    `  <string>${xmlEscape(APP_NAME)}</string>`,
    '  <key>CFBundleDisplayName</key>',
    `  <string>${xmlEscape(APP_NAME)}</string>`,
    '  <key>CFBundleExecutable</key>',
    `  <string>${xmlEscape(APP_ID)}</string>`,
    '  <key>CFBundlePackageType</key>',
    '  <string>APPL</string>',
    '  <key>CFBundleShortVersionString</key>',
    `  <string>${xmlEscape(version)}</string>`,
    '  <key>CFBundleVersion</key>',
    `  <string>${xmlEscape(bundleVersion)}</string>`,
  ];
  if (hasIcon) {
    lines.push('  <key>CFBundleIconFile</key>', '  <string>icon.icns</string>');
  }
  lines.push(
    '  <key>LSMinimumSystemVersion</key>',
    '  <string>11.0</string>',
    '  <key>NSHighResolutionCapable</key>',
    '  <true/>',
    '</dict>',
    '</plist>',
    '',
  );
  return lines.join('\n');
}

function buildPlan(options) {
  const { target, version, bin } = options;
  const platform = platformForTarget(target);
  const arch = archForTarget(target);
  const folder = `${APP_ID}-${version}-${platform}-${arch}`;
  const exe = platform === 'windows' ? '.exe' : '';

  // A --target build lands in target/<triple>/release/; a plain host build
  // lands in target/release/. Prefer the triple directory, fall back for hosts.
  const candidates = [path.join(ROOT, 'target', target, 'release', `${APP_ID}${exe}`)];
  if (HOST_TRIPLES.get(`${process.platform}-${process.arch}`) === target) {
    candidates.push(path.join(ROOT, 'target', 'release', `${APP_ID}${exe}`));
  }
  const binary = bin ?? candidates.find((file) => fs.existsSync(file)) ?? candidates[0];

  const entries = [];
  const addBinary = (dest) =>
    entries.push({ dest, source: binary, mode: 0o755, kind: 'binary' });
  const addLicense = (dest) => entries.push({ dest, source: LICENSE, kind: 'license' });
  const addReadme = (dest) =>
    entries.push({ dest, content: readmeFor(platform, version), kind: 'generated' });

  let appDirectory = null;

  if (platform === 'linux') {
    addBinary(`${folder}/${APP_ID}`);
    addLicense(`${folder}/LICENSE`);
    addReadme(`${folder}/README.txt`);
    entries.push({ dest: `${folder}/${APP_ID}.desktop`, content: desktopEntry(), kind: 'generated' });
    const icon = findAsset('icon-256.png', 'icon-512.png');
    if (icon) entries.push({ dest: `${folder}/${APP_ID}.png`, source: icon, kind: 'icon' });
  } else if (platform === 'windows') {
    addBinary(`${APP_ID}.exe`);
    addLicense('LICENSE');
    addReadme('README.txt');
  } else {
    const icon = findAsset('icon.icns');
    // The archive holds the app bundle at its root; LICENSE and README stay
    // inside the bundle so they travel with it.
    appDirectory = `${APP_NAME}.app`;
    addBinary(`${appDirectory}/Contents/MacOS/${APP_ID}`);
    entries.push({
      dest: `${appDirectory}/Contents/Info.plist`,
      content: infoPlist(version, Boolean(icon)),
      kind: 'generated',
    });
    if (icon) entries.push({ dest: `${appDirectory}/Contents/Resources/icon.icns`, source: icon, kind: 'icon' });
    addLicense(`${appDirectory}/Contents/Resources/LICENSE`);
    addReadme(`${appDirectory}/Contents/Resources/README.txt`);
  }

  const extension = platform === 'linux' ? 'tar.gz' : 'zip';
  return {
    platform,
    arch,
    folder,
    binary,
    binaryCandidates: candidates,
    entries,
    appDirectory,
    archive: path.join(options.out, `${folder}.${extension}`),
  };
}

function printDryRun(plan, options) {
  console.log(`dry run: ${APP_NAME} ${options.version} for ${options.target} (${plan.platform}/${plan.arch})`);
  console.log(`archive: ${plan.archive}`);
  console.log('entries:');
  for (const entry of plan.entries) {
    let origin = 'generated';
    if (entry.content === undefined) {
      origin = path.relative(ROOT, entry.source) || entry.source;
      if (!fs.existsSync(entry.source)) origin += ' [missing]';
      if (entry.kind === 'binary') origin += ` (binary; searched ${plan.binaryCandidates.join(', ')})`;
    }
    console.log(`  ${entry.dest}  <- ${origin}`);
  }
  if (plan.platform === 'macos') {
    console.log(`post: codesign --force --deep -s - "${plan.appDirectory}"`);
  }
  if (!fs.existsSync(plan.binary)) {
    console.log(`note: binary is not built: ${plan.binary}`);
  }
}

function psQuote(value) {
  return value.replaceAll("'", "''");
}

function stagePackage(plan, options) {
  const stage = fs.mkdtempSync(path.join(os.tmpdir(), 'nerd-package-'));
  try {
    for (const entry of plan.entries) {
      const dest = path.join(stage, entry.dest);
      fs.mkdirSync(path.dirname(dest), { recursive: true });
      if (entry.content !== undefined) {
        fs.writeFileSync(dest, entry.content);
      } else {
        fs.copyFileSync(entry.source, dest);
      }
      if (entry.mode) fs.chmodSync(dest, entry.mode);
    }

    fs.mkdirSync(options.out, { recursive: true });
    fs.rmSync(plan.archive, { force: true });

    if (plan.platform === 'linux') {
      execFileSync('tar', ['-czf', plan.archive, '-C', stage, plan.folder], { stdio: 'inherit' });
    } else if (plan.platform === 'windows') {
      const source = path.join(stage, '*');
      const script =
        `Compress-Archive -Path '${psQuote(source)}' ` +
        `-DestinationPath '${psQuote(plan.archive)}' -Force`;
      execFileSync('powershell', ['-NoProfile', '-NonInteractive', '-Command', script], { stdio: 'inherit' });
    } else {
      const app = path.join(stage, plan.appDirectory);
      execFileSync('codesign', ['--force', '--deep', '-s', '-', app], { stdio: 'inherit' });
      execFileSync('ditto', ['-c', '-k', '--keepParent', app, plan.archive], {
        stdio: 'inherit',
      });
    }
  } finally {
    fs.rmSync(stage, { recursive: true, force: true });
  }
}

function main() {
  const options = parseArgs(process.argv.slice(2));
  validate(options);
  const plan = buildPlan(options);

  if (options.dryRun) {
    printDryRun(plan, options);
    return;
  }

  if (plan.platform === 'windows' && process.platform !== 'win32') {
    fail('Windows archives are built on Windows (PowerShell Compress-Archive)');
  }
  if (plan.platform === 'macos' && process.platform !== 'darwin') {
    fail('macOS archives are built on macOS (codesign and ditto)');
  }

  for (const entry of plan.entries) {
    if (entry.content !== undefined) continue;
    if (!entry.source || !fs.existsSync(entry.source)) {
      if (entry.kind === 'binary') {
        fail(`binary not found: ${plan.binary} (built and searched: ${plan.binaryCandidates.join(', ')})`);
      }
      fail(`input not found: ${entry.source}`);
    }
    if (!fs.statSync(entry.source).isFile()) fail(`input is not a file: ${entry.source}`);
  }

  stagePackage(plan, options);

  const digest = createHash('sha256').update(fs.readFileSync(plan.archive)).digest('hex');
  console.log(`archive: ${plan.archive}`);
  console.log(`bytes: ${fs.statSync(plan.archive).size}`);
  console.log(`sha256: ${digest}`);
}

main();
