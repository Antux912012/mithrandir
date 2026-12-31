# SPDX-FileCopyrightText: 2026 Antonio De Gaetano <antux912012@users.noreply.github.com>
# SPDX-License-Identifier: GPL-3.0-or-later
{
  description = "Mithrandir — Native GTK4 & Libadwaita GNU/Linux System Optimizer, Cleaner, Elrond AI & Power Manager";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  };

  outputs = { self, nixpkgs }:
    let
      supportedSystems = [ "x86_64-linux" "aarch64-linux" ];
      forAllSystems = nixpkgs.lib.genAttrs supportedSystems;
    in
    {
      packages = forAllSystems (system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
        in
        {
          default = pkgs.rustPlatform.buildRustPackage {
            pname = "mithrandir";
            version = "2.0.0";

            src = self;

            cargoLock = {
              lockFile = ./Cargo.lock;
            };

            buildFeatures = [ "gui" "ai" ];

            nativeBuildInputs = with pkgs; [
              pkg-config
              wrapGAppsHook4
              desktop-file-utils
              glib
            ];

            buildInputs = with pkgs; [
              gtk4
              libadwaita
              glib
              dbus
              openssl
              polkit
              hicolor-icon-theme
              gsettings-desktop-schemas
            ];

            postInstall = ''
              ln -sf $out/bin/mithrandir $out/bin/mithrandir-rs
              if [ -f $out/bin/mithrandir-glamdring-helper ]; then
                mkdir -p $out/libexec
                mv $out/bin/mithrandir-glamdring-helper $out/libexec/mithrandir-glamdring-helper
              fi
              install -Dm644 data/io.github.antux912012.Mithrandir.desktop \
                $out/share/applications/io.github.antux912012.Mithrandir.desktop
              install -Dm644 data/io.github.antux912012.Mithrandir.gschema.xml \
                $out/share/glib-2.0/schemas/io.github.antux912012.Mithrandir.gschema.xml
              glib-compile-schemas $out/share/glib-2.0/schemas
              install -Dm644 data/io.github.antux912012.Mithrandir.metainfo.xml \
                $out/share/metainfo/io.github.antux912012.Mithrandir.metainfo.xml
              install -Dm644 data/io.github.antux912012.Mithrandir.policy \
                $out/share/polkit-1/actions/io.github.antux912012.Mithrandir.policy
              install -Dm644 data/99-mithrandir-power.rules \
                $out/lib/udev/rules.d/99-mithrandir-power.rules
              mkdir -p $out/share/icons/hicolor
              cp -r data/icons/hicolor/* $out/share/icons/hicolor/
            '';

            meta = with pkgs.lib; {
              description = "Native GTK4 & Libadwaita GNU/Linux System Optimizer, Cleaner, Elrond AI & Power Manager";
              homepage = "https://github.com/Antux912012/mithrandir";
              license = licenses.gpl3Plus;
              mainProgram = "mithrandir";
              platforms = [ "x86_64-linux" "aarch64-linux" ];
            };
          };
        });

      devShells = forAllSystems (system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
        in
        {
          default = pkgs.mkShell {
            inputsFrom = [ self.packages.${system}.default ];
            packages = with pkgs; [
              cargo
              rustc
              gdb
              git
            ];
          };
        });
    };
}
