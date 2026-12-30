{
  description = "Xen Android development shell";
  # Pin the release archive, including its version metadata, on every machine.
  inputs.nixpkgs.url = "tarball+https://releases.nixos.org/nixos/unstable/nixos-27.05pre1139489.a349d4b3ce42/nixexprs.tar.xz";
  inputs.rust-overlay = {
    url = "github:oxalica/rust-overlay";
    inputs.nixpkgs.follows = "nixpkgs";
  };

  outputs = { nixpkgs, rust-overlay, ... }:
    let
      system = "x86_64-linux";
      pkgs = import nixpkgs {
        inherit system;
        overlays = [ rust-overlay.overlays.default ];
      };
      rust = pkgs.rust-bin.stable."1.100.1".default.override {
        targets = [ "aarch64-linux-android" ];
      };
      version = "0.11.1";
      archive = platform: hash: pkgs.fetchurl {
        url = "https://github.com/longbridge/nsh/releases/download/v${version}/nsh-${platform}.tar.gz";
        inherit hash;
      };
      nsh = pkgs.stdenvNoCC.mkDerivation {
        pname = "nsh";
        inherit version;
        src = archive "linux-x86_64" "sha256-JFhRGxmOMeLFYaXKSsNLyE0PS88zWe/2mA08IzhQh7U=";
        android = archive "android" "sha256-VRdJ15tlao54bm4w1HWgVbbAF5hnZYmxff1OCElPj4k=";
        nativeBuildInputs = [ pkgs.autoPatchelfHook pkgs.makeWrapper ];
        buildInputs = [ pkgs.stdenv.cc.cc.lib ];
        # Only the CLI is a Linux binary. Preserve all Android libraries as shipped.
        dontAutoPatchelf = true;
        dontStrip = true;
        installPhase = ''
          mkdir -p $out/bin $out/libexec $out/share
          install -m755 bin/nsh $out/libexec/nsh
          autoPatchelf $out/libexec
          tar -xzf "$android" -C $out/share --strip-components=1
          makeWrapper $out/libexec/nsh $out/bin/nsh --set-default NSH_RUNTIME $out/share/runtime
        '';
      };
    in {
      packages.${system}.default = nsh;
      devShells.${system}.default = pkgs.mkShell {
        packages = [ nsh rust pkgs.jdk21_headless pkgs.jq pkgs.patch ];
        JAVA_HOME = "${pkgs.jdk21_headless}/lib/openjdk";
        LIBCLANG_PATH = "${pkgs.llvmPackages.libclang.lib}/lib";
        shellHook = ''
          if [ -z "''${ANDROID_NDK_HOME:-}" ] && [ -d "''${ANDROID_HOME:-}/ndk/27.1.12297006" ]; then
            export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/27.1.12297006"
          fi
        '';
      };
    };
}
