Name:           dragon-desktop
Version:        0.1.0
Release:        1%{?dist}
Summary:        Lightweight modern Wayland desktop shell built on Weston

License:        GPL-3.0-only
URL:            https://github.com/jfguarracino/dragon_desktop
Source0:        %{url}/archive/v%{version}/dragon_desktop-%{version}.tar.gz
ExclusiveArch:  x86_64

BuildRequires:  cargo
BuildRequires:  rust
BuildRequires:  pkgconfig(wayland-client)
BuildRequires:  pkgconfig(cairo)
BuildRequires:  pkgconfig(pango)
BuildRequires:  pkgconfig(gtk+-3.0)
BuildRequires:  pkgconfig(gdk-pixbuf-2.0)
BuildRequires:  pkgconfig(vte-2.91)

Requires:       weston >= 13
Requires:       cairo
Requires:       pango
Requires:       gtk3
Requires:       gdk-pixbuf2
Requires:       librsvg2
Recommends:     dragon-applets = %{version}-%{release}

%description
Dragon Desktop is a standalone, pure-Rust Wayland desktop environment layered
non-invasively on top of Weston via LD_PRELOAD hooks and a dedicated
wayland-sessions entry. It features a floating bottom panel, morphing workspace
pills, zero-GPU frosted wallpaper glass, a floating Start Menu, Quick Settings
popover, optional Dragon Spotlight launcher, and snap-and-tile window management.

%package -n dragon-applets
Summary:        Optional bundled utility applets for Dragon Desktop
Requires:       %{name} = %{version}-%{release}
Requires:       vte291

%description -n dragon-applets
Companion Rust/GTK3 utility applets for Dragon Desktop: terminal emulator,
audio mixer, network manager, Bluetooth manager, night-light redshift,
system monitor, hardware viewer, text editor, and camera viewer.

%prep
%autosetup -n dragon_desktop-%{version}

%build
cargo build --release --workspace --locked

%check
cargo test --workspace --locked

%install
./scripts/install.sh --core-only --prefix %{_prefix} --destdir %{buildroot}
install -d %{buildroot}%{_bindir}
for bin in dragon-terminal dragon-audio dragon-network dragon-bluetooth \
           dragon-redshift dragon-system-monitor dragon-hardware \
           dragon-editor dragon-camera; do
    install -m 0755 "target/release/${bin}" "%{buildroot}%{_bindir}/${bin}"
done

%files
%license LICENSE
%doc README.md docs/USER_MANUAL.md
%{_bindir}/dragon-appearance
%{_bindir}/dragon-display
%{_bindir}/dragon-theme-manager
%{_bindir}/dragon-panel
%{_bindir}/dragon-tile
%{_bindir}/dragon-power
%{_bindir}/dragon-lock
%{_bindir}/dragon-start-menu
%{_bindir}/dragon-session
%{_bindir}/dragon-preview
%{_prefix}/lib/dragon/libdragon_shell.so
%{_prefix}/lib/dragon/libdragon_wm.so
%{_prefix}/lib/dragon/libdragon_terminal_hook.so
%{_libexecdir}/dragon-desktop-shell
%{_datadir}/dragon/
/usr/share/wayland-sessions/dragon.desktop

%files -n dragon-applets
%license LICENSE
%{_bindir}/dragon-terminal
%{_bindir}/dragon-audio
%{_bindir}/dragon-network
%{_bindir}/dragon-bluetooth
%{_bindir}/dragon-redshift
%{_bindir}/dragon-system-monitor
%{_bindir}/dragon-hardware
%{_bindir}/dragon-editor
%{_bindir}/dragon-camera

%changelog
* Mon Dec 21 2026 Dragon Desktop Contributors <maintainers@dragon-desktop.local> - 0.1.0-1
- Initial standalone Dragon Desktop release (Milestones 1-6)
