<h1 align="center">MoonTask</h1>

<p align="center">A task manager for Windows, written in Rust and drawn on the graphics card. Part of FoolMoon.<br>
<a href="#türkçe">Türkçe</a></p>

## What it does

- **Programs, speed, startup and services** in one window that keeps answering while the PC is busy.
- **Ctrl+Shift+Esc**, if you want it to open MoonTask.
- **Tells you about a program that keeps the PC busy**, in FoolMoon's notch; sooner while you are in a focus session.
- **Gives memory back** when its window is not in use.
- **Its settings are in FoolMoon too**: Settings > Apps changes them from there, at once while it runs and at its next start otherwise.
- **Updates only from its own releases** here.

## With the other FoolMoon apps

MoonTask wears the look chosen in FoolMoon the moment it changes. When that look is liquid glass, its window is a live pane: it blurs
what is behind it, bends it at the edge and catches the light there.
It is installed and updated from [FoolMoon](https://github.com/zaorenn/foolmoon-launcher) → Apps, and works the same without FoolMoon.

## Build

```powershell
cargo build -p argus-service --release --bin argus-taskmgr-launcher --bin argus-taskmgr-recover
cargo build --manifest-path src-gpui/Cargo.toml --release --bin moontask
```

The folders and crates keep the names of the original (`argus-…`), and its longer documentation is in [docs-en](docs-en/README.md).

## Licence

AGPL-3.0-or-later, see [LICENSE](LICENSE). MoonTask is made from [Argus](https://github.com/Ray-lea/Argus) by Ray-lea, under the same licence; the
copyright of that work stays with its author. What it carries from others is in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).

---

## Türkçe

Windows için, Rust ile yazılmış, ekran kartıyla çizilen bir görev yöneticisi. FoolMoon'un parçası.

- **Programlar, hız, başlangıç ve hizmetler** tek pencerede; bilgisayar meşgulken de yanıt verir.
- İstersen **Ctrl+Shift+Esc** onu açar.
- Bilgisayarı uzun süre meşgul eden programı FoolMoon'un notch'unda haber verir.
- **Ayarları FoolMoon'da da var**: Ayarlar > Uygulamalar'dan değişir; uygulama açıksa hemen, kapalıysa bir sonraki açılışında uygulanır.
- Yalnızca buradaki kendi sürümlerinden güncellenir.

**Kurulum:** FoolMoon → Uygulamalar. **Lisans:** AGPL-3.0-or-later; Ray-lea'nın [Argus](https://github.com/Ray-lea/Argus) projesi üzerine kuruludur.
