{
  description = "no_std Modbus RTU PDU parser and encoder";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    crane.url = "github:ipetkov/crane";
    flake-utils.url = "github:numtide/flake-utils";
  };

  outputs =
    {
      self,
      nixpkgs,
      rust-overlay,
      crane,
      flake-utils,
      ...
    }:
    flake-utils.lib.eachDefaultSystem (
      system:
      let
        pkgs = import nixpkgs {
          inherit system;
          overlays = [ rust-overlay.overlays.default ];
        };

        rustToolchain = pkgs.rust-bin.stable."1.98.0".default.override {
          extensions = [
            "rust-src"
            "clippy"
            "rustfmt"
          ];
          targets = [ "thumbv7em-none-eabi" ];
        };

        craneLib = (crane.mkLib pkgs).overrideToolchain rustToolchain;

        # Keep in sync with `rust-version` in the workspace Cargo.toml.
        msrvToolchain = pkgs.rust-bin.stable."1.87.0".default;
        craneLibMsrv = (crane.mkLib pkgs).overrideToolchain msrvToolchain;

        # cleanCargoSource only keeps Rust/Cargo-relevant files; the
        # reference-corpus test also needs its checked-in fixture data,
        # and the FFI crate needs its checked-in header, cbindgen config,
        # and C smoke test present for the header-diff and
        # ffi-smoke-test checks.
        src = pkgs.lib.fileset.toSource {
          root = ./.;
          fileset = pkgs.lib.fileset.unions [
            (craneLib.fileset.commonCargoSources ./.)
            ./crates/mbrtu/tests/fixtures
            ./crates/mbrtu-ffi/include
            ./crates/mbrtu-ffi/cbindgen.toml
            ./crates/mbrtu-ffi/tests
          ];
        };

        commonArgs = {
          inherit src;
          strictDeps = true;
          pname = "mbrtu-workspace";
          version = "0.1.2";
        };

        cargoArtifacts = craneLib.buildDepsOnly commonArgs;

        mbrtu-cli = craneLib.buildPackage (
          commonArgs
          // {
            inherit cargoArtifacts;
            pname = "mbrtu-cli";
            cargoExtraArgs = "-p mbrtu-cli";
          }
        );

        mbrtu = craneLib.buildPackage (
          commonArgs
          // {
            inherit cargoArtifacts;
            pname = "mbrtu";
            cargoExtraArgs = "-p mbrtu";
            doCheck = false;
          }
        );

        mbrtu-ffi = craneLib.buildPackage (
          commonArgs
          // {
            inherit cargoArtifacts;
            pname = "mbrtu-ffi";
            cargoExtraArgs = "-p mbrtu-ffi";
            doCheck = false;
            postInstall = ''
              mkdir -p $out/include
              cp crates/mbrtu-ffi/include/mbrtu.h $out/include/
            '';
          }
        );
      in
      {
        packages = {
          default = mbrtu-cli;
          inherit mbrtu-cli mbrtu mbrtu-ffi;
        };

        checks = {
          inherit mbrtu-cli mbrtu mbrtu-ffi;

          tests = craneLib.cargoTest (commonArgs // { inherit cargoArtifacts; });

          clippy = craneLib.cargoClippy (
            commonArgs
            // {
              inherit cargoArtifacts;
              cargoClippyExtraArgs = "--workspace --all-targets -- -D warnings";
            }
          );

          fmt = craneLib.cargoFmt { inherit src; };

          docs = craneLib.mkCargoDerivation (
            commonArgs
            // {
              inherit cargoArtifacts;
              pnameSuffix = "-docs";
              buildPhaseCargoCommand = "RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps --all-features";
              installPhaseCommand = "mkdir -p $out";
            }
          );

          msrv = craneLibMsrv.cargoTest (
            commonArgs // { cargoArtifacts = craneLibMsrv.buildDepsOnly commonArgs; }
          );

          no-std-verify = craneLib.mkCargoDerivation (
            commonArgs
            // {
              inherit cargoArtifacts;
              pnameSuffix = "-nostd-verify";
              buildPhaseCargoCommand = "cargo build -p mbrtu --target thumbv7em-none-eabi";
              installPhaseCommand = "mkdir -p $out";
            }
          );

          # Regenerates the C header with the pinned cbindgen version and
          # fails if it differs from the checked-in
          # crates/mbrtu-ffi/include/mbrtu.h, catching drift between the
          # Rust FFI surface and the committed header (mirrors rustls-ffi's
          # CI check).
          header-diff = craneLib.mkCargoDerivation (
            commonArgs
            // {
              inherit cargoArtifacts;
              pnameSuffix = "-header-diff";
              nativeBuildInputs = [ pkgs.rust-cbindgen ];
              buildPhaseCargoCommand = ''
                cbindgen --config crates/mbrtu-ffi/cbindgen.toml --crate mbrtu-ffi --output generated-mbrtu.h
                diff -u crates/mbrtu-ffi/include/mbrtu.h generated-mbrtu.h
              '';
              installPhaseCommand = "mkdir -p $out";
            }
          );

          # Builds the FFI staticlib, compiles crates/mbrtu-ffi/tests/smoke.c
          # against the committed header and links it statically, then runs
          # it. Proves the header and the compiled library agree with each
          # other (ABI-compatible) and that decoding actually produces
          # correct field values from C, not just that it links.
          ffi-smoke-test = craneLib.mkCargoDerivation (
            commonArgs
            // {
              inherit cargoArtifacts;
              pnameSuffix = "-ffi-smoke-test";
              buildPhaseCargoCommand = ''
                cargo build -p mbrtu-ffi --release
                $CC -Wall -Wextra -Werror -o ffi_smoke \
                  crates/mbrtu-ffi/tests/smoke.c \
                  -I crates/mbrtu-ffi/include \
                  target/release/libmbrtu_ffi.a \
                  -lpthread -ldl -lm
                ./ffi_smoke
              '';
              installPhaseCommand = "mkdir -p $out";
            }
          );
        };

        devShells.default = pkgs.mkShell {
          inputsFrom = [ mbrtu-cli ];
          packages = [
            rustToolchain
            pkgs.rust-analyzer
            pkgs.cargo-outdated
            pkgs.cargo-machete
          ];
        };

        # builds the browser demo (demo/build.sh)
        devShells.demo = pkgs.mkShell {
          packages = [
            (pkgs.rust-bin.stable."1.98.0".default.override { targets = [ "wasm32-unknown-unknown" ]; })
          ];
        };

        # cargo fuzz needs nightly for sanitizer flags
        devShells.fuzz = pkgs.mkShell {
          packages = [
            (pkgs.rust-bin.nightly.latest.default.override { extensions = [ "rust-src" ]; })
            pkgs.cargo-fuzz
          ];
        };
      }
    );
}
