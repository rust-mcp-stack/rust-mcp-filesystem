# Changelog

## [0.5.2](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.5.1...v0.5.2) (2026-12-25)


### 🐛 Bug Fixes

* Get_file_info for an allowed root directory ([#108](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/108)) ([f5f5cbd](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/f5f5cbdd7f3a96f9e601321ed2ac67f08a30ed31))
* Stream ZIP extraction and enforce expansion limits ([#109](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/109)) ([cb87790](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/cb877902c5179d3967c1feb42f0273ba4825b462))

## [0.5.1](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.5.0...v0.5.1) (2026-12-05)


### 🐛 Bug Fixes

* Respond to server/discover before initialize ([#104](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/104)) ([#105](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/105)) ([978d046](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/978d046a00227d7ba97d6eb38eb195c7db35a833))

## [0.5.0](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.4.5...v0.5.0) (2026-11-28)


### ⚠ BREAKING CHANGES

* share resolved directory handles via Arc ([#102](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/102))
* FsEntry.dir is now Arc<Dir>. Wrap manually constructed handles with Arc::new and use Arc::clone to share an entry's root handle.

### 🐛 Bug Fixes

* Share directory handles across entries ([#99](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/99)) ([7cbc675](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/7cbc675498b8e1731b53fe2852119f937c423493))


### 🚜 Code Refactoring

* Share resolved directory handles via Arc ([#102](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/102)) ([0767ed8](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/0767ed8607dddf41da03589b827b5cce80b6e40b))

## [0.4.5](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.4.4...v0.4.5) (2026-08-29)


### 🐛 Bug Fixes

* Support Windows UNC share paths as allowed directories ([#96](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/96)) ([db51e96](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/db51e96d19a465827b9e508a104b988360233a26))

## [0.4.4](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.4.3...v0.4.4) (2026-08-27)


### 🐛 Bug Fixes

* Prevent symlink path-traversal escape via cap-std sandboxing ([#94](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/94)) ([5128138](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/512813826e74d938010ac1475978f14aef9a5343))

## [0.4.3](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.4.2...v0.4.3) (2026-08-09)


### 🚀 Features

* Update rust-mcp-sdk from 0.8 to 1.0 ([#89](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/89)) ([3e67c08](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/3e67c08e888320a50b2621e33603b89cc40eacd6))


### 🐛 Bug Fixes

* Dynamic Windows drive mount detection for non-Windows hosts ([e8a7b7c](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/e8a7b7c9e3ec88223bc9b9c1d8fdb9d6cd9316b1))
* Normalize Windows drive paths for mounted roots ([#88](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/88)) ([418f837](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/418f837b395e290c0efbeae1a4c4503417e96a2f))
* Prevent path-traversal sandbox escape in filesystem operations ([#91](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/91)) ([1356567](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/135656723036e4ee59707f547b4521168677e625))

## [0.4.2](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.4.1...v0.4.2) (2026-05-18)


### 🚀 Features

* Replace async-zip with zip + rc-zip-tokio crates ([#85](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/85)) ([3c4d33a](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/3c4d33a894e10e1eb414a20714b2c3099ec6a5ac))

## [0.4.1](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.4.0...v0.4.1) (2026-03-15)


### 🚀 Features

* Add --disable-tools CLI option to disable specific tools ([#79](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/79)) ([1c8a53d](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/1c8a53d9f16d6278e6d26bc33113fd36e213fdc5))
* Add crates.io publish workflow and cargo installation docs ([#81](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/81)) ([695c3da](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/695c3da5518da792c39eaf3f7e13673cc0ad0be5))


### 🐛 Bug Fixes

* Fail on multiple matches by default and add replaceAll option for bulk replacement ([#77](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/77)) ([8f1e2a3](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/8f1e2a321b842b917c3acbfb9209db35742cd833))
* Return InvalidConfig error instead of panicking for invalid directories ([#80](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/80)) ([fcb5552](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/fcb5552535027999397f5a740a72396b274b8c2f))

## [0.4.0](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.3.9...v0.4.0) (2026-01-03)


### ⚙️ Miscellaneous Chores

* Release 0.4.0 ([60f28c2](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/60f28c2b458a9f305bba59cb25ef4aefb0d7c189))

## [0.3.9](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.3.8...v0.3.9) (2026-01-03)


### 🚀 Features

* Upgrade to rust-mcp-sdk 0.8.x and MCP 2025-11-25 ([#73](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/73)) ([db8fe94](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/db8fe941c8a227c1e41c15dedd074954696faead))


### 🐛 Bug Fixes

* Tail_file read from the ending not beginning ([#70](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/70)) ([8656d9f](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/8656d9f2b71ea0e3d44c141b6dba63664341e1f5))

## [0.3.8](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.3.7...v0.3.8) (2025-10-31)


### ⚙️ Miscellaneous Chores

* Release 0.3.8 ([38f2919](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/38f29190b167bc36de4f33edae3bd63f61567aa7))
* Release 0.3.8 ([9030cbb](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/9030cbbabca1bca1992a93a63a9d01b367e0d83e))

## [0.3.7](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.3.6...v0.3.7) (2025-10-31)


### 🚀 Features

* Update document and installers with npm support ([#68](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/68)) ([5b78516](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/5b785169e5522cf28097f4b9781462ddfb73aeb2))


### 🐛 Bug Fixes

* Ignore client root change notification when it is not enabled by server ([#65](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/65)) ([3ca810a](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/3ca810ade142d91d14d1d138e9cc8f5680b35ec5))

## [0.3.6](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.3.5...v0.3.6) (2025-10-15)


### 🐛 Bug Fixes

* Update docker image ([#57](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/57)) ([0924e77](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/0924e77d14b0e233fbc862a0dda4066dd9c724ec))

## [0.3.5](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.3.4...v0.3.5) (2025-10-06)


### 🐛 Bug Fixes

* Duplicate tool name ([#55](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/55)) ([eb72f6d](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/eb72f6d6d7ba8074c78190cc317a93af90609975))

## [0.3.4](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.3.3...v0.3.4) (2025-10-04)


### 🚀 Features

* Add support for brace expansion in glob patterns ([#52](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/52)) ([5be0b32](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/5be0b32f0cd878db600a0740cd960b089742a907))


### 📚 Documentation

* Updated documentation with installation and dockerhub registry ([10949df](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/10949df1f0019a52795bd0b19a70cc1ea39cffb3))

## [0.3.3](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.3.2...v0.3.3) (2025-09-22)


### 🐛 Bug Fixes

* Dockerhub mcp-registry issue ([#48](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/48)) ([e482836](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/e482836b57b1786815bd87d2f50a7cd0488fbbf9))

## [0.3.2](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.3.1...v0.3.2) (2025-09-21)


### 🚀 Features

* Support environment variables ([#46](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/46)) ([b241a97](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/b241a976519b488323ef68f927a21b6e24be3126))

## [0.3.1](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.3.0...v0.3.1) (2025-09-21)


### ⚙️ Miscellaneous Chores

* Release 0.3.1 ([8177514](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/81775149765025a5a420762ebd8c3a09921601b3))

## [0.3.0](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.2.3...v0.3.0) (2025-09-21)


### 🚀 Features

* Add multiple new tools + enhancements ([#44](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/44)) ([6188eb3](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/6188eb3b54e58fad8bf22488b306bf3523f60cda))
* Add new tool for reading media files (Image / Audio) ([#43](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/43)) ([534d803](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/534d8036cdd2e9b7e6d6635bce136949acc32518))
* Implement mcp roots protocol support ([#41](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/41)) ([df715f1](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/df715f13bddb1c980513ef87ec3911c8cade1bce))


### ⚙️ Miscellaneous Chores

* Release 0.3.0 ([4a01d17](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/4a01d1725319ced7324e24e71922a2f9a59ebb9e))

## [0.2.3](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.2.2...v0.2.3) (2025-08-30)


### 🐛 Bug Fixes

* Issue-37 panic in search files content tool ([#38](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/38)) ([1f7b985](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/1f7b985ffc5bf6b6c00225c6755f1ae068fad1d5))
* Update rust-mcp-sdk dependency to the latest ([#39](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/39)) ([9174be8](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/9174be8c9286eb5245a4e0537e803dfff51a4cee))

## [0.2.2](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.2.1...v0.2.2) (2025-07-05)


### 🐛 Bug Fixes

* Homebrew build issue ([da85e41](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/da85e4122ca67219d80d5b2946004bbc7986cef9))

## [0.2.1](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.2.0...v0.2.1) (2025-07-05)


### 🚀 Features

* Enhance directory_tree response with metadata ([#30](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/30)) ([41e7424](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/41e742401fdf0d09f74084d3ead6082bd7e51384))

## [0.2.0](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.1.10...v0.2.0) (2025-07-05)


### ⚠ BREAKING CHANGES

* upgrade to latest MCP protocol (2025-06-18) ([#29](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/29))

### 🚀 Features

* Add list_directory_with_sizes MCP Tool for Directory Listing with File Sizes ([#27](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/27)) ([15121c8](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/15121c8d1605366ea5185f6a9e2ffd7036693d13))
* Upgrade to latest MCP protocol (2025-06-18) ([#29](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/29)) ([cd6af1b](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/cd6af1bfc14dab4b2ba68b014be860c8e9668667))


### 🐛 Bug Fixes

* Directory tree tool result ([#26](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/26)) ([01f956e](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/01f956efdde5fdd0e5fd14f30e4ebdac53d728f7))

## [0.1.10](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.1.9...v0.1.10) (2025-06-18)


### 🚀 Features

* Implement a new mcp tool for searching files content ([#23](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/23)) ([950149a](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/950149aa30542c8ffcba040de614861eda4b68da))

## [0.1.9](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.1.8...v0.1.9) (2025-05-29)


### 🐛 Bug Fixes

* File edit operation by adding bounds check ([#20](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/20)) ([4fedd50](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/4fedd5090e3204aee8f9dff9442953b8d2993616))

## [0.1.8](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.1.7...v0.1.8) (2025-05-25)


### 🐛 Bug Fixes

* Support clients with older versions of mcp protocol ([#17](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/17)) ([4c14bde](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/4c14bde9f9233535cdf0cb17127ed15a24d2650a))

## [0.1.7](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.1.6...v0.1.7) (2025-05-25)


### 🚀 Features

* Update mcp-sdk dependency for smaller binary size ([3db8038](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/3db80384a9d7c975229cceb5a78e0c0e2cb6f2ef))

## [0.1.6](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.1.5...v0.1.6) (2025-05-25)


### 🚀 Features

* Upgrade to latest MCP schema version ([f950fcf](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/f950fcf086da51115426796e474ba1d6180e3b01))


### 🐛 Bug Fixes

* Issue 12 edit_file tool panics ([#14](https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/14)) ([25da5a6](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/25da5a674a0455d9e752da65b5fcb94053aa40b1))

## [0.1.5](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.1.4...v0.1.5) (2025-05-01)


### 🚀 Features

* Improve tools descriptions ([1f9fa19](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/1f9fa193bc09e45179fa1c42e00b1e67c979e134))
* Improve tools descriptions ([f3129e7](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/f3129e7188986899f099e9bf211fb1b960081645))

## [0.1.4](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.1.3...v0.1.4) (2025-04-28)


### 🚀 Features

* Update rust-mcp-sdk and outdated dependencies ([cf62128](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/cf62128d2845566fc900aaee62f5932f6bda0e72))
* Update rust-mcp-sdk to latest version ([c59b685](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/c59b6854f5df6fd2d98232eff72e9a635cb08bd5))

## [0.1.3](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.1.2...v0.1.3) (2025-04-18)


### 🐛 Bug Fixes

* Update cargo dist ([4ded5ca](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/4ded5cae9fc292dfea821f82aeaea5eea2c069ca))

## [0.1.2](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.1.1...v0.1.2) (2025-04-18)


### 🐛 Bug Fixes

* Cargo dist update ([8ef4393](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/8ef43935a5fb92df33da36e12812de004e337a57))

## [0.1.1](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.1.0...v0.1.1) (2025-04-18)


### ⚙️ Miscellaneous Chores

* Release 0.1.1 ([d9c0fb6](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/d9c0fb608bf8fe799ca0b6b853c8299226362531))

## [0.1.0](https://github.com/rust-mcp-stack/rust-mcp-filesystem/compare/v0.1.0...v0.1.0) (2025-04-18)


### ⚙️ Miscellaneous Chores

* Release 0.1.0 ([042f817](https://github.com/rust-mcp-stack/rust-mcp-filesystem/commit/042f817ab05129706e532991ef14fc7a4d23bda6))
