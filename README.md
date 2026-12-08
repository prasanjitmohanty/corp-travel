# Corp Travel

A monorepo for a Rust API, a Next.js web frontend, and a React Native app for
Android and iOS.

## Structure

```text
apps/
  api/       Rust + Axum HTTP API
  web/       Next.js App Router + TypeScript
  mobile/    React Native + Expo + TypeScript
Cargo.toml   Rust workspace
package.json npm workspaces for web and mobile
```

JavaScript dependencies are installed from the repository root with one
`package-lock.json`. Rust dependencies use the root `Cargo.lock`. Commit both
lockfiles.

## Prerequisites

- Node.js 22.18+ and npm 10+.
- A current stable [Rust toolchain](https://rustup.rs/), including Cargo,
  rustfmt, and Clippy.
- For mobile: Expo Go on a physical device, or Android Studio with an Android
  emulator. The iOS simulator requires macOS and Xcode.
- Local native builds additionally require the
  [Expo native development prerequisites](https://docs.expo.dev/guides/local-app-development/),
  including the Android SDK/JDK for Android or Xcode/CocoaPods for iOS.

## Install

```sh
npm install
cargo fetch
```

Use `npm ci` instead of `npm install` for clean, lockfile-based installs.

## Development

Start the local foundation services:

```sh
cp .env.example .env
docker compose up -d
docker compose ps
```

PostgreSQL, Redis, Redpanda, and Redpanda Console are available with the
defaults in `.env.example`. Override their ports or credentials by editing
`.env`.

Run Turborepo-coordinated workspace tasks:

```sh
npm run turbo:build
npm run turbo:lint
npm run turbo:typecheck
npm run turbo:check
```

Run the API and web application together:

```sh
npm run dev
```

Or run each application in its own terminal:

```sh
npm run dev:api      # http://127.0.0.1:8080
npm run dev:web      # http://localhost:3000
npm run dev:mobile   # Expo dev server; scan the QR code with Expo Go
```

Open the mobile app in an emulator or simulator:

```sh
npm run android
npm run ios
```

The starter screens are independent of the API. The API provides a health
endpoint:

```sh
curl http://127.0.0.1:8080/health
# {"status":"ok","service":"corp-travel-api"}
```

The backend binds to loopback by default. Override its listen address with an
environment variable:

```sh
API_ADDR=0.0.0.0:8080 npm run dev:api
RUST_LOG=debug npm run dev:api
```

The API reads environment variables from the shell; it does not automatically
load `.env` files. For future device-to-API requests, use `10.0.2.2:8080` from the
Android emulator, `127.0.0.1:8080` from the iOS simulator, or your computer's LAN
IP from a physical device. Non-loopback access requires the backend to bind to
`0.0.0.0` and the firewall to allow the port. Use HTTPS for deployed APIs; add an
explicit CORS policy if calling the API directly from a browser.

## Checks and builds

```sh
npm run check       # Web lint, Rust formatting/Clippy, TS checks, Rust tests
npm run build       # Release Rust API and production Next.js build
npm run build:api
npm run build:web
```

Start the production web server with `npm run start --workspace=@corp-travel/web`.
The backend binary is `target/release/corp-travel-api`.

Expo generates native projects when needed; generated `ios/` and `android/`
folders are ignored. Generate and run a local native build with:

```sh
npm run native:android --workspace=@corp-travel/mobile
npm run native:ios --workspace=@corp-travel/mobile
```

For signed distribution builds, configure your own application identifiers and
signing credentials, then use
[EAS Build](https://docs.expo.dev/build/introduction/) or the native build tools.
Persist native configuration in Expo app config/config plugins rather than
editing ignored generated projects.
