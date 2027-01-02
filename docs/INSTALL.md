# Installing Pranish

This guide is in simple English first, then in Hinglish below.

---

## English

### What you need

Pranish builds native programs by writing C11 and calling a C compiler. To build and run `.pn` programs from source you need:

1. **Rust** (`cargo` and `rustc`)
2. **A C compiler** (`gcc`, `clang`, or `zig cc`)

If you have a custom C compiler, set the `CC` environment variable (for example `CC=clang` or `CC="zig cc"`).

### Linux

1. Install Rust from [rustup.rs](https://rustup.rs) and a C compiler (`sudo apt install gcc` on Debian/Ubuntu, or `sudo dnf install gcc` on Fedora).
2. Run the install script (no `sudo` needed):
   ```sh
   sh tools/install.sh
   ```
   It installs `pranish` to `~/.local/bin/pranish` (or `$PRANISH_PREFIX/bin` if set). You can run it again safely to update.

### macOS

1. Install Apple's command-line tools (provides `clang` as `cc`):
   ```sh
   xcode-select --install
   ```
2. Install Rust from [rustup.rs](https://rustup.rs).
3. Run:
   ```sh
   sh tools/install.sh
   ```

### Android phones (Termux)

1. Install [Termux](https://termux.dev) from F-Droid or GitHub Releases.
2. Inside Termux, install Rust and Clang:
   ```sh
   pkg update
   pkg install rust clang
   ```
3. Inside the Pranish folder, run:
   ```sh
   sh tools/install.sh
   ```
   It installs directly into Termux's `$PREFIX/bin` (no root needed) and is safe to run again.

### Windows

1. Install Rust from [rustup.rs](https://rustup.rs) (or `winget install Rustlang.Rustup`).
2. Install either:
   - **MinGW-w64** (`gcc` or `clang`), for example: `winget install BrechtSanders.WinLibs.POSIX.UCRT`
   - or **Zig** (`zig cc`), for example: `winget install zig.zig`
3. In PowerShell, run:
   ```powershell
   .\tools\install.ps1
   ```
   It installs `pranish.exe` to `%LOCALAPPDATA%\Programs\Pranish\bin` (no admin needed), adds that folder to your user `PATH` if not already there, and is safe to run again.

### Creating packages

On Linux, macOS, or a POSIX shell, run:
```sh
sh tools/package.sh
```
This writes a `.tar.gz` archive into `dist/`. On Linux it also creates a `.deb` when `dpkg-deb` is installed and a `.rpm` when `rpmbuild` is installed.

### Try it

```sh
pranish new hello
pranish run hello
pranish check hello/src/main.pn --lang hi
```

### What was actually tested

Checked on 29 December 2026:

- **macOS (Apple Silicon):** the test suite, `tools/install.sh` (run twice) and the `.tar.gz` from `tools/package.sh` were run and work.
- **Windows x86_64, Linux x86_64, Linux arm64:** the C that the compiler writes for 41 test and example programs **compiles** with `zig cc` for these systems. Those programs were **not run** there.
- **Linux x86_64 (Ubuntu 26.04):** the full checks, `tools/install.sh`, the `.tar.gz` and the `.deb` were run. The `.deb` was unpacked and its program ran; it was not installed with `apt`. `.rpm` was never built.
- **Windows:** `tools/install.ps1` was never run.
- **Android (Termux)** and **macOS (Intel):** not tested.
- **`.github/workflows/release.yml`:** never run on GitHub.

---

## Hinglish

### Kya chahiye

Pranish `.pn` code ko C11 mein badalkar ek C compiler se native program banata hai. Source se chalane ke liye do cheezein chahiye:

1. **Rust** (`cargo` aur `rustc`)
2. **Ek C compiler** (`gcc`, `clang`, ya `zig cc`)

Agar aap apna pasandida C compiler chalana chahte hain, to `CC` set kar sakte hain (jaise `CC=clang` ya `CC="zig cc"`).

### Linux

1. [rustup.rs](https://rustup.rs) se Rust aur package manager se `gcc` install karein (`sudo apt install gcc` ya `sudo dnf install gcc`).
2. Bina `sudo` ke install script chalayein:
   ```sh
   sh tools/install.sh
   ```
   Ye `pranish` ko `~/.local/bin/pranish` mein rakhta hai (ya `$PRANISH_PREFIX/bin` mein). Dobara chalane par bhi koi dikkat nahi hoti.

### macOS

1. Terminal mein C compiler ke liye chalayein:
   ```sh
   xcode-select --install
   ```
2. [rustup.rs](https://rustup.rs) se Rust install karein.
3. Chalayein:
   ```sh
   sh tools/install.sh
   ```

### Android phone (Termux)

1. F-Droid ya GitHub Releases se [Termux](https://termux.dev) install karein.
2. Termux kholkar Rust aur Clang install karein:
   ```sh
   pkg update
   pkg install rust clang
   ```
3. Pranish folder ke andar chalayein:
   ```sh
   sh tools/install.sh
   ```
   Ye bina root ke seedha Termux ke `$PREFIX/bin` mein install kar deta hai. Dobara chalana bilkul safe hai.

### Windows

1. [rustup.rs](https://rustup.rs) se Rust install karein (ya `winget install Rustlang.Rustup`).
2. Ek C compiler install karein:
   - **MinGW-w64** (`gcc` ya `clang`), jaise `winget install BrechtSanders.WinLibs.POSIX.UCRT`
   - ya **Zig** (`zig cc`), jaise `winget install zig.zig`
3. PowerShell mein chalayein:
   ```powershell
   .\tools\install.ps1
   ```
   Ye bina admin ke `%LOCALAPPDATA%\Programs\Pranish\bin` mein `pranish.exe` rakhta hai, user `PATH` mein jorta hai, aur dobara chalane par duplicate nahi banata.

### Package banana

```sh
sh tools/package.sh
```
Ye `dist/` folder mein `.tar.gz` banata hai. Linux par agar `dpkg-deb` ho to `.deb` aur `rpmbuild` ho to `.rpm` bhi banata hai.

### Chala kar dekhein

```sh
pranish new hello
pranish run hello
pranish check hello/src/main.pn --lang hi
```

### Kaun-kaun se system sach mein test hue hain

29 December 2026 ko jaancha gaya:

- **macOS (Apple Silicon):** tests, `tools/install.sh` (do baar) aur `tools/package.sh` ka `.tar.gz` chala kar dekha, chalte hain.
- **Windows x86_64, Linux x86_64, Linux arm64:** 41 test aur example programs ka C code `zig cc` se in systems ke liye **compile** ho gaya. Wahan **chalaya nahi** gaya.
- **Linux x86_64 (Ubuntu 26.04):** poori jaanch, `tools/install.sh`, `.tar.gz` aur `.deb` chala kar dekhe. `.deb` ko khol kar uska program chalaya; `apt` se install nahi kiya. `.rpm` kabhi nahi banaya gaya.
- **Windows:** `tools/install.ps1` kabhi nahi chalaya gaya.
- **Android (Termux)** aur **macOS (Intel):** test nahi hua.
- **`.github/workflows/release.yml`:** GitHub par kabhi nahi chala.
