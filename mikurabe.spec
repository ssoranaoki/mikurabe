Name:           mikurabe
Version:        0.2.0
Release:        1%{?dist}
Summary:        Image comparison viewer with synchronized zoom and pan

License:        MIT
URL:            https://github.com/ssoranaoki/mikurabe
Source0:        %{name}-%{version}.tar.gz
# cargo vendor の結果（vendor/ を含む）。scripts/build-rpm.sh が作る
Source1:        %{name}-%{version}-vendor.tar.xz

BuildRequires:  cargo
BuildRequires:  rust
BuildRequires:  gcc
BuildRequires:  pkgconfig(gtk4)
BuildRequires:  pkgconfig(libadwaita-1)
BuildRequires:  desktop-file-utils
BuildRequires:  appstream

# Rust の静的リンクで debuginfo を作らない素朴な形にしている
%global debug_package %{nil}

%description
mikurabe lays out several images side by side and keeps their zoom and
position in sync so that they can be compared closely.

%prep
%autosetup -n %{name}-%{version}
tar -xJf %{SOURCE1}
mkdir -p .cargo
cat > .cargo/config.toml <<'CFG'
[source.crates-io]
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "vendor"
CFG

%build
cargo build --release --locked --offline

%install
install -Dpm 0755 target/release/%{name} %{buildroot}%{_bindir}/%{name}
install -Dpm 0644 data/io.github.ssoranaoki.Mikurabe.desktop \
    %{buildroot}%{_datadir}/applications/io.github.ssoranaoki.Mikurabe.desktop
install -Dpm 0644 data/io.github.ssoranaoki.Mikurabe.metainfo.xml \
    %{buildroot}%{_metainfodir}/io.github.ssoranaoki.Mikurabe.metainfo.xml
install -Dpm 0644 data/icons/hicolor/scalable/apps/io.github.ssoranaoki.Mikurabe.svg \
    %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/io.github.ssoranaoki.Mikurabe.svg
install -Dpm 0644 data/icons/hicolor/scalable/apps/io.github.ssoranaoki.Mikurabe-symbolic.svg \
    %{buildroot}%{_datadir}/icons/hicolor/symbolic/apps/io.github.ssoranaoki.Mikurabe-symbolic.svg

%check
desktop-file-validate %{buildroot}%{_datadir}/applications/io.github.ssoranaoki.Mikurabe.desktop
appstreamcli validate --no-net %{buildroot}%{_metainfodir}/io.github.ssoranaoki.Mikurabe.metainfo.xml

%files
%license LICENSE
%{_bindir}/%{name}
%{_datadir}/applications/io.github.ssoranaoki.Mikurabe.desktop
%{_metainfodir}/io.github.ssoranaoki.Mikurabe.metainfo.xml
%{_datadir}/icons/hicolor/scalable/apps/io.github.ssoranaoki.Mikurabe.svg
%{_datadir}/icons/hicolor/symbolic/apps/io.github.ssoranaoki.Mikurabe-symbolic.svg

%changelog
* Sun Dec 06 2026 ssoranaoki <75925354+ssoranaoki@users.noreply.github.com> - 0.2.0-1
- ComfyUI の候補選び: シード・プロンプトの情報欄、★・× の印と JSON、starred/ へ移す

* Sun Dec 06 2026 ssoranaoki <75925354+ssoranaoki@users.noreply.github.com> - 0.1.0-1
- 初版
