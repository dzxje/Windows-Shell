# Nguồn và ghi công / Sources and credits

**Tiếng Việt.** Thanh tác vụ, menu Start và các bảng nhanh trong Windows Shell được làm từ **Smooth** của
[fursonek](https://github.com/fursonek) và những người đóng góp. Ý tưởng, thiết kế và phần lớn mã của phần đó là của họ. Bản sửa của phần
này từng có tên Barely. Nếu bạn thích nó, hãy ủng hộ [dự án gốc](https://github.com/fursonek/smooth). Tệp, Tác vụ, Cài đặt, nút tròn và bộ
cài được viết riêng cho dự án này, trên các thư viện của Smooth.

**English.** The taskbar, the Start menu and the quick panels in Windows Shell are made from **Smooth** by
[fursonek](https://github.com/fursonek) and its contributors. The idea, the design and most of the code of that part are theirs. The changed
copy was called Barely before. If you like it, please support [the original project](https://github.com/fursonek/smooth). Files, Task
Manager, Settings, the round buttons and the installer were written for this project, on top of the libraries of Smooth.

| Part | Folder | From | Licence |
|---|---|---|---|
| Taskbar, Start menu, panels | `crates/shell`, `core`, `platform` | [Smooth](https://github.com/fursonek/smooth) 0.6.0, commit [`f8599a8`](https://github.com/fursonek/smooth/commit/f8599a83c7216d11eca02cb884f4af203839281f), changed by [dzxje](https://github.com/dzxje) since 26 December 2026 | GPL-3.0 |
| Drawing, colours, movement | `crates/compose`, `shapes`, `motion` | the same | MIT or Apache-2.0, texts in their folders |
| Files, Task Manager, Settings, round buttons, installer | `crates/files`, `files-core`, `tasks`, `tasks-core`, `settings`, `window`, `buttons`, `takeover`, `setup` | this project, dzxje | GPL-3.0 |

What was changed in the part from Smooth is listed in [docs/BARELY.md](docs/BARELY.md#what-differs-from-the-original). The git history of
the original is kept, so every change still carries the name of its author.

## People who wrote Smooth

By their names in git, up to the commit above. The current list: [Contributors](https://github.com/fursonek/smooth/graphs/contributors).

> fursonek, 23xjzjdfqif123175, 9050nasser, \_0xCAFEBABE\_, Aaditya Singh, aakashmutum, Abirbhav Rajkhowa, ADITYA SINHA, Akash Saladi,
> Alex, Arda Karataş, Arth, Benoit ZELSMANN, bilal\_dev, BlackSoul1337, CJ, CosmologicalButter, cremedebacuri, D666, Daksh Rawat, Damian
> Owczarek, Danielxpj, David Dimitriev, DeadforKen, demacrook, desmonub, Diza Dezire, dlndaii, electr0, Francisco Sobral, Gaurav-Rajawat,
> giorno3247, Gleb, Hasher95, Istiak Ahamed, jeezy, Ji Kunjie, Jnyananjan Sarkar, juminai, KST\_Ghost, ltwpzhg3794-cmyk, luh3o, lunar-me,
> Max, miguepaintball, MihCWats, MMETehrani, nazunamoe, nevzery, NikolaJyun, Omar A., p4c1f1cu5, pavelsiller, Rudy Mizrahi Celekli,
> Sakazux, Samuel M, Shizhuo Liu, SIVASAI, Swetank Pritam, SYED AAMAIR SHAREEF AHMED, tilltus, ulquiorra., uqruu8, vijay, Vinayak Raj,
> VitorAf0nso, Vladimir D., W4L0KI, webtools-dotcom, X1nDi, Xiasts, yanexx01, Yash Rawalkar, Yogesh, Yuvraj Sarvaiya, Zelenák Sándor
> János, Ángel Quiroz, 紗Y

## Libraries

| Library | Licence |
|---|---|
| [windows-rs](https://github.com/microsoft/windows-rs) | MIT or Apache-2.0 |
| [serde](https://github.com/serde-rs/serde), [serde_json](https://github.com/serde-rs/json), [toml](https://github.com/toml-rs/toml) | MIT or Apache-2.0 |
| [zip](https://github.com/zip-rs/zip2), [winresource](https://github.com/BenjaminRi/winresource) | MIT |
| [zlib-rs](https://github.com/trifectatechfoundation/zlib-rs) | Zlib |

The libraries these use themselves are named in `Cargo.lock`. All of them may be used in a GPL-3.0 program.

## Other

- Weather: [Open-Meteo](https://open-meteo.com), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).
- [WinRust](https://github.com/HuhDept/WinRust) gave the idea of a whole set of programs. No code was taken from it.
- Written with the help of Claude Code (Anthropic) and Antigravity (Google).

Windows Shell is not affiliated with or endorsed by Microsoft. Windows is a trademark of Microsoft.
