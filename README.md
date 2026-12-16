# MoonTask

Modern, ultra-responsive Windows Task Manager for the **FoolMoon Ecosystem**, built in Rust & GPUI.

Derived from [Ray-lea/Argus](https://github.com/Ray-lea/Argus) under the **GNU Affero General Public License v3.0 or later (AGPL-3.0-or-later)**.

## FoolMoon Ecosystem Enhancements
- **Live Shared Theme Sync (`%APPDATA%\FoolMoon\shared\theme.json`):** Automatically matches your FoolMoon Studio material — including **Editorial Cream Matte Paper**, **Blood Moon Matte Velvet**, and **Nebula Matte Indigo** — live without restarting.
- **Lower Resource Footprint:** Removed GPUI profiler build overhead and added a smart idle working-set trimmer (`SetProcessWorkingSetSizeEx`) so cold startup pages return to Windows automatically.
- **Faster View Logic:** Zero-allocation ASCII collation keys and fast first-byte-skip case-insensitive search filtering in `argus-view-logic`.
- **Ecosystem Discovery:** Registers itself in `%APPDATA%\FoolMoon\shared\apps.json` for FoolMoon Launcher, Notch, and Hub.

## License

This project is licensed under **AGPL-3.0-or-later**, retaining full upstream copyright and license terms from [Ray-lea/Argus](https://github.com/Ray-lea/Argus). See [LICENSE](LICENSE).
