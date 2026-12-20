# W1-T1 初版依赖与许可清册

**G1-license-inventory · HOLD（发布许可复核）**。清册覆盖实际 staging DLL、进程实载模块和 Cargo.lock。项目源码声明见 ../../LICENSE。

## 实际 staging 文件

| 文件 | 来源 / 实际包 | SHA-256 | 包声明许可 | 复核 |
|---|---|---|---|---|
| `gaseq-smoke.exe` | `E:\gaseq-rust\gaseq-rs\target\release\gaseq-smoke.exe`<br>gaseq-shell / Release | `b5a1d5a262fe975bedc276ad12796a5729b66103a8ed469694667ec65c5c0113` | BSD-3-Clause；含 Rust 依赖 | HOLD 汇总通知 |
| `cantera_shared.dll` | `E:\gaseq-rust\envs\ct32-win\Library\bin\cantera_shared.dll`<br>libcantera 3.2.0 h0728cb6_0 | `011f0ba896e0ad976ae25e8f70493e95f376c6bd1aa7662712f567b332005a96` | BSD-3-Clause | HOLD 审核实际许可文本与通知 |
| `fmt.dll` | `E:\gaseq-rust\envs\ct32-win\Library\bin\fmt.dll`<br>fmt 12.0.0 h29169d4_0 | `c6a44c6fedfd5e4bb7c075401f72db44719aab23ee86b9a409e5cd502a9d3a8a` | MIT | HOLD 审核实际许可文本与通知 |
| `hdf5.dll` | `E:\gaseq-rust\envs\ct32-win\Library\bin\hdf5.dll`<br>hdf5 1.14.6 nompi_hace45bc_111 | `49a8736f42acaabce3a1cfca7fcbd1f1c2879a29143a95603f29faebc004a2b1` | BSD-3-Clause | HOLD 审核实际许可文本与通知 |
| `openblas.dll` | `E:\gaseq-rust\envs\ct32-win\Library\bin\openblas.dll`<br>libopenblas 0.3.34 pthreads_h952cde7_2 | `d0073463ce449d6bb4a3f720b1ebf8a858b49ca2e376271585a7f75f6a1795d8` | BSD-3-Clause | HOLD 审核实际许可文本与通知 |
| `sundials_core.dll` | `E:\gaseq-rust\envs\ct32-win\Library\bin\sundials_core.dll`<br>sundials 7.5.0 hfc9163e_1 | `ab76c8378bef31486831c27457977f8db20eeaf5a308bf52caa2511ba0357397` | BSD-3-Clause | HOLD 审核实际许可文本与通知 |
| `sundials_cvodes.dll` | `E:\gaseq-rust\envs\ct32-win\Library\bin\sundials_cvodes.dll`<br>sundials 7.5.0 hfc9163e_1 | `29f6a0cc790c2471b3788361679ee527e037d760f78af974a2ae32d814e3542e` | BSD-3-Clause | HOLD 审核实际许可文本与通知 |
| `sundials_idas.dll` | `E:\gaseq-rust\envs\ct32-win\Library\bin\sundials_idas.dll`<br>sundials 7.5.0 hfc9163e_1 | `51a57d63d7aa430da62aa87bb0d6b6eab4e1efb06694e1d448c6bd713c60b0d6` | BSD-3-Clause | HOLD 审核实际许可文本与通知 |
| `sundials_sunlinsollapackband.dll` | `E:\gaseq-rust\envs\ct32-win\Library\bin\sundials_sunlinsollapackband.dll`<br>sundials 7.5.0 hfc9163e_1 | `0979d5fbf0f71bfbca9980d768650b18f37f38b71484c01255f201f88efbc174` | BSD-3-Clause | HOLD 审核实际许可文本与通知 |
| `sundials_sunlinsollapackdense.dll` | `E:\gaseq-rust\envs\ct32-win\Library\bin\sundials_sunlinsollapackdense.dll`<br>sundials 7.5.0 hfc9163e_1 | `1fe96efb68db39e06fc7503041ec13d2485fb31c7464c648bec5267ca080e7ce` | BSD-3-Clause | HOLD 审核实际许可文本与通知 |
| `yaml-cpp.dll` | `E:\gaseq-rust\envs\ct32-win\Library\bin\yaml-cpp.dll`<br>yaml-cpp 0.8.0 h5112557_1 | `c15dae2c127510ffb1cfb46732768aa7071f97a06bc79b0e7d2c4dace4b7d538` | MIT | HOLD 审核实际许可文本与通知 |
| `libcrypto-3-x64.dll` | `E:\gaseq-rust\envs\ct32-win\Library\bin\libcrypto-3-x64.dll`<br>openssl 3.6.5 hf411b9b_0 | `7ff26fb03c914b87e22f55c6abed6eda0bfbfc628f9c1f1fde67993ddf1f8d47` | Apache-2.0 | HOLD 审核实际许可文本与通知 |
| `libcurl.dll` | `E:\gaseq-rust\envs\ct32-win\Library\bin\libcurl.dll`<br>libcurl 8.24.0 hbbc124c_0 | `04e10da8fc055208026b03275c7165a23dfed3b50905a14fc3cfd9b244569275` | curl | HOLD 审核实际许可文本与通知 |
| `szip.dll` | `E:\gaseq-rust\envs\ct32-win\Library\bin\szip.dll`<br>libaec 1.1.8 h78347af_1 | `773bee94d772ae2d14a5e50aa6582850a0468341970dac1c2fdc8b107ed36d2a` | BSD-2-Clause | HOLD 审核实际许可文本与通知 |
| `zlib.dll` | `E:\gaseq-rust\envs\ct32-win\Library\bin\zlib.dll`<br>libzlib 1.3.2 h6590445_4 | `60c49bbb5ef31b5c46e159b1fffa4ce806d1ca0bbc51c065d22cb3987c6ca108` | Zlib | HOLD 审核实际许可文本与通知 |
| `liblapack.dll` | `E:\gaseq-rust\envs\ct32-win\Library\bin\liblapack.dll`<br>liblapack 3.11.0 12_hd232482_openblas | `efcef2b6df6cc9d67291a8625fc2e35419b10648b6744a2526e661fe56cacad9` | BSD-3-Clause | HOLD 审核实际许可文本与通知 |
| `sundials_sunmatrixband.dll` | `E:\gaseq-rust\envs\ct32-win\Library\bin\sundials_sunmatrixband.dll`<br>sundials 7.5.0 hfc9163e_1 | `1ad671859662cec8b55ae45f72cf8e64f0701604eb8673b456e9ddcb464cb872` | BSD-3-Clause | HOLD 审核实际许可文本与通知 |
| `sundials_sunmatrixdense.dll` | `E:\gaseq-rust\envs\ct32-win\Library\bin\sundials_sunmatrixdense.dll`<br>sundials 7.5.0 hfc9163e_1 | `bb043eacba409ceb6a99e11b7f87977a879ee03709700ef61fee31b43404ac3d` | BSD-3-Clause | HOLD 审核实际许可文本与通知 |
| `libssh2.dll` | `E:\gaseq-rust\envs\ct32-win\Library\bin\libssh2.dll`<br>libssh2 1.11.1 h7d29b90_3 | `d6c5396f79c474cf5ec155e012daf9d025bda37c6bbf62344ba77e70a6983c87` | BSD-3-Clause | HOLD 审核实际许可文本与通知 |
| `psl-5.dll` | `E:\gaseq-rust\envs\ct32-win\Library\bin\psl-5.dll`<br>libpsl 0.23.1 h6a2ebfe_4 | `c91d69cfcb4d33c141bd632531ded1e0e6c9381f115c94bc31abb2c1236ddbac` | MIT | HOLD 审核实际许可文本与通知 |
| `icuuc79.dll` | `E:\gaseq-rust\envs\ct32-win\Library\bin\icuuc79.dll`<br>icu 79.1 h5112557_0 | `2029b7604d21c4f03139ca7c59726f2aced8cb6e45665f3166d1ab9b5579d1c8` | MIT | HOLD 审核实际许可文本与通知 |
| `icudt79.dll` | `E:\gaseq-rust\envs\ct32-win\Library\bin\icudt79.dll`<br>icu 79.1 h5112557_0 | `f3443cf33599cc636ab54d214b95bd64bd13f30e1083b892f7fc419f9f99b7a8` | MIT | HOLD 审核实际许可文本与通知 |

## Conda 包许可文本证据

对照 conda 包缓存中的 info/licenses 文件，记录相对路径与 SHA-256。

| 包 | 许可文本路径与 SHA-256 |
|---|---|
| fmt 12.0.0 h29169d4_0 | `info/licenses/LICENSE` `07580f2a3b35709ce703d523f447b242f6dfec7582a8c0df102c7fa2849375f8` |
| hdf5 1.14.6 nompi_hace45bc_111 | `info/licenses/COPYING` `587b532c4c27b64ecff3192d6189e149231934a00c753a401d4559231af7f7a7` |
| icu 79.1 h5112557_0 | `info/licenses/LICENSE` `e09827667e0bb3c808b2a463548ba814a5e6249b67353234d70c8dfc2bcc417d` |
| libaec 1.1.8 h78347af_1 | `info/licenses/LICENSE.txt` `9fdabba96fbc46af0ca018f86329f1e06e873b25801732001128d5afca265e36` |
| libcantera 3.2.0 h0728cb6_0 | `info/licenses/License.txt` `e92980b9712ce20e73898a97b0116889e84e07f548d6be8591e87dcad79c41bb` |
| libcurl 8.24.0 hbbc124c_0 | `info/licenses/COPYING` `82f2f4427d6545ee5aaac4f0b80428da6cc8ba41c2cf5da3a03680ec327b9681` |
| liblapack 3.11.0 12_hd232482_openblas | `info/licenses/LICENSE.txt` `c52691f010a91c8ef71062f01d62dcef465fd14bd5ff8b47155cee2480c1d844` |
| libopenblas 0.3.34 pthreads_h952cde7_2 | `info/licenses/lapack-netlib/LICENSE` `978539245c405775bf347b1256c36df4daf8b69a64b099e94b1d53742201621e`<br>`info/licenses/LICENSE` `190b5a9c8d9723fe958ad33916bd7346d96fab3c5ea90832bb02d854f620fcff` |
| libpsl 0.23.1 h6a2ebfe_4 | `info/licenses/LICENSE` `e7c9f0d8498d28a360a7e8293ea70fd7bd952955b636938322c13d60a03b5a45` |
| libssh2 1.11.1 h7d29b90_3 | `info/licenses/COPYING` `f7f9633cf9ff2f1333f3d7ce46973a8716a4d2a2815ad56f30d437d5fea7bafe` |
| libzlib 1.3.2 h6590445_4 | `info/licenses/LICENSE` `e32ff4e00d9d94930537635291da39e7e612703334bf6fde8c7f1686fe8a45a2` |
| openssl 3.6.5 hf411b9b_0 | `info/licenses/LICENSE.txt` `7d5450cb2d142651b8afa315b5f238efc805dad827d91ba367d8516bc9d49e7a` |
| sundials 7.5.0 hfc9163e_1 | `info/licenses/sundials/LICENSE` `82e5e9cca9bd75cfb9fa5bdc39a8bc35622a3e76445be542b36fd57e9ba8c30b`<br>`info/licenses/superlu_mt/License.txt` `5ae57ff762cfa3a25d10f8fe88dcc861194a35e8753a5877fce0828a3b02f915` |
| yaml-cpp 0.8.0 h5112557_1 | `info/licenses/LICENSE` `aa6fcc27be034e41e21dd832f9175bfe694a48491d9e14ff0fa278e19ad14f1b` |

## 实载 Windows 系统模块

共 54 个加载模块。表中其余 32 项来自证据所列系统目录。

| 文件 | 路径 | SHA-256 |
|---|---|---|
| `ADVAPI32.dll` | `C:\WINDOWS\System32\ADVAPI32.dll` | `85dcf04481d8362bc3b47b9a63db52d7ed9d5af90a28cf3532d9354e568d26a6` |
| `bcrypt.dll` | `C:\WINDOWS\SYSTEM32\bcrypt.dll` | `fb658b74aea2fc655d86e6f567c69e251a527c413a750d3952a7830fc715b446` |
| `CFGMGR32.dll` | `C:\WINDOWS\SYSTEM32\CFGMGR32.dll` | `8f1d9eb7e0315ab1b07970d15016953e22aedd44fe70337ca9c592983495506d` |
| `combase.dll` | `C:\WINDOWS\System32\combase.dll` | `b9136a89f90897b8423b10dea838babbf1b6318fd717a37c9dd638caa0a305e3` |
| `CRYPT32.dll` | `C:\WINDOWS\System32\CRYPT32.dll` | `bca7a7a91c758b78c7fb9b6fcc6b72dcb2c660aae809b402a2ade9999ac5df6b` |
| `dbgeng.dll` | `C:\WINDOWS\SYSTEM32\dbgeng.dll` | `bfa188b10eb64a94f1eb59bfb0f8d85eb5dfc803cd0f6b5c554816fe311a236e` |
| `dbghelp.dll` | `C:\WINDOWS\SYSTEM32\dbghelp.dll` | `547a1a6b57ca6c3d77bf8a1ab1096377c11e7c35d28622463729daf28841e578` |
| `dbgmodel.dll` | `C:\WINDOWS\SYSTEM32\dbgmodel.dll` | `b1711ae13f4385c2c12e694c8a549c01bcee1f77e149fb792329eefbe4e61798` |
| `GDI32.dll` | `C:\WINDOWS\System32\GDI32.dll` | `772c73e294a4c5f5e0d4146288af95287a85c074d3aee3fa9f320dc010d7dbfe` |
| `gdi32full.dll` | `C:\WINDOWS\System32\gdi32full.dll` | `cdb6e40c9d5e5d0ea32eca7fbec65841ac73b527696dd49c20d1e8369d79767b` |
| `IMM32.DLL` | `C:\WINDOWS\System32\IMM32.DLL` | `a0a5953dbe06dc43af9bc617139bf2cfe1c3976403f9682ee8d8d470a94a2364` |
| `IPHLPAPI.DLL` | `C:\WINDOWS\SYSTEM32\IPHLPAPI.DLL` | `75c96c32969e9e1c13590287a63fb124af734bf4984fcb545cbc95523405cb2b` |
| `KERNEL32.DLL` | `C:\WINDOWS\System32\KERNEL32.DLL` | `970e5e15eed7d53c8b88e06ddc71884c31804f1cb5286abf01fbce39b7f0e29f` |
| `KERNELBASE.dll` | `C:\WINDOWS\System32\KERNELBASE.dll` | `9eb6768c3020992f8f616f7edfead6254dd6d4c6042d1468d790ec3004cb4bbc` |
| `MSVCP140.dll` | `C:\WINDOWS\SYSTEM32\MSVCP140.dll` | `def46aa6a8f72f27bafac0c43334419486a4d1dcdb6c479a8ef7034b3e1fa4cb` |
| `msvcp_win.dll` | `C:\WINDOWS\System32\msvcp_win.dll` | `b9dacd83201e59bb74e5282d8f0dcc8c428525409b4bc458a39eb8d2a9373a9a` |
| `msvcrt.dll` | `C:\WINDOWS\System32\msvcrt.dll` | `fc1447db4e4814cbcb002179a8003a41f383fc417879f628727043cab8c25093` |
| `ntdll.dll` | `C:\WINDOWS\SYSTEM32\ntdll.dll` | `a0f81bf5c610c0ff0a550adc020a58446f214790c748057bb575042e972e6a34` |
| `OLEAUT32.dll` | `C:\WINDOWS\System32\OLEAUT32.dll` | `3b1e3a9338a0d56dff16ad80423654eb6d63d16f0672666d5f7de6a90b7b1e86` |
| `RPCRT4.dll` | `C:\WINDOWS\System32\RPCRT4.dll` | `35fa5f92f985cba9b33bc5f17968211d84ebb910d639ba2db8f35596befca6a6` |
| `sechost.dll` | `C:\WINDOWS\System32\sechost.dll` | `bfba167e580dd8ceecc0ebf6087fc6dfac4e3a0d5fe53494ae26e7313df00878` |
| `Secur32.dll` | `C:\WINDOWS\SYSTEM32\Secur32.dll` | `4050dfd0d4e04e8d013cb16c09d90c2177e2b7e4f102f5931187b2bd0c9d14fc` |
| `SHLWAPI.dll` | `C:\WINDOWS\System32\SHLWAPI.dll` | `855aa0dc138d81ce2491f5c96cbcbc33d72eac697d6b447b80e81b9a378a320a` |
| `SSPICLI.DLL` | `C:\WINDOWS\SYSTEM32\SSPICLI.DLL` | `3cd898a6e69c0aeac1aaccb1494944fb36e3fec873e1840105b097edc0954184` |
| `ucrtbase.dll` | `C:\WINDOWS\System32\ucrtbase.dll` | `dedb7611e1abc1ff3852dcac3d4c93a048d729e25b061973b9969f22698f14ca` |
| `USER32.dll` | `C:\WINDOWS\System32\USER32.dll` | `4f66c3c584276f7df0dbfb78332315990ef81276661c8eacd8ba93197931ff91` |
| `VCRUNTIME140.dll` | `C:\WINDOWS\SYSTEM32\VCRUNTIME140.dll` | `184146852727a9db4eea06178716bec3cdbb1015c911f6b0f915b184ad7775b2` |
| `VCRUNTIME140_1.dll` | `C:\WINDOWS\SYSTEM32\VCRUNTIME140_1.dll` | `e6bfb3662ab4b1969a73441dbe35c96d51441b6bff8cf1fe7430bd5b246ca605` |
| `win32u.dll` | `C:\WINDOWS\System32\win32u.dll` | `5db5c7ceec0b8c19344d3720bb3548ad01831966d27d766204429d3147e46ecc` |
| `WLDAP32.dll` | `C:\WINDOWS\System32\WLDAP32.dll` | `3cba45dcac099db5cb52095f3c068917055fce2bf62655dd4f4b0fdba1a41afd` |
| `WS2_32.dll` | `C:\WINDOWS\System32\WS2_32.dll` | `d4dbce9799d1b6260b20c595f212496a0d3067428a0b5a1a9a33d325f6ca1a4b` |
| `XmlLite.dll` | `C:\WINDOWS\SYSTEM32\XmlLite.dll` | `fa7955b5ee4a9cba238b224425a1ed89321e78e5b3687bde979195e052f35434` |

## Cargo.lock 全量依赖

含构建期、其他目标和仅锁定的依赖。许可表达式来自精确版本 Cargo.toml，crate 归档 SHA-256 与 Cargo.lock 核对。

| crate | 版本 | Cargo.toml 声明 | 归档 SHA-256 |
|---|---|---|---|
| anstyle | 1.0.15 | MIT OR Apache-2.0 | `6c7a9e344b352bef7873e51ff425c2f90d5aa2a252db2b84289c93ff30beb3d7` |
| block-buffer | 0.10.4 | MIT OR Apache-2.0 | `3078c7629b62d3f0439517fa394996acacc5cbc91c5a20d8c658e77abd503a71` |
| cc | 1.2.57 | MIT OR Apache-2.0 | `7a0dd1ca384932ff3641c8718a02769f1698e7563dc6974ffd03346116310423` |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 | `4e7648175b45a9a48536d676f68d918270699102aa8dab5496df06904c914600` |
| clap | 4.6.10 | MIT OR Apache-2.0 | `50066ca966813ca8957ee15361752f19424a8ff620dbe9c8993d9f99d99b04b3` |
| clap_builder | 4.6.10 | MIT OR Apache-2.0 | `a0ed97c96ef4efb3cc84e09fa388df4463e7cc3224ec38d7b1d9e45749333590` |
| clap_lex | 1.1.2 | MIT OR Apache-2.0 | `e0921b3876b3a1df8a1c9f912e7f94342458022c2e84288015893d83c4d62a79` |
| codespan-reporting | 0.13.1 | Apache-2.0 | `af491d569909a7e4dee0ad7db7f5341fef5c614d5b8ec8cf765732aba3cff681` |
| cpufeatures | 0.2.17 | MIT OR Apache-2.0 | `59ed5838eebb26a2bb2e58f6d5b5316989ae9d08bab10e0e6d103e656d1b0280` |
| crypto-common | 0.1.7 | MIT OR Apache-2.0 | `78c8292055d1c1df0cce5d180393dc8cce0abec0a7102adb6c7b1eef6016d60a` |
| cxx | 1.0.194 | MIT OR Apache-2.0 | `747d8437319e3a2f43d93b341c137927ca70c0f5dabeea7a005a73665e247c7e` |
| cxx-build | 1.0.194 | MIT OR Apache-2.0 | `b0f4697d190a142477b16aef7da8a99bfdc41e7e8b1687583c0d23a79c7afc1e` |
| cxxbridge-cmd | 1.0.194 | MIT OR Apache-2.0 | `d0956799fa8678d4c50eed028f2de1c0552ae183c76e976cf7ca8c4e36a7c328` |
| cxxbridge-flags | 1.0.194 | MIT OR Apache-2.0 | `23384a836ab4f0ad98ace7e3955ad2de39de42378ab487dc28d3990392cb283a` |
| cxxbridge-macro | 1.0.194 | MIT OR Apache-2.0 | `e6acc6b5822b9526adfb4fc377b67128fdd60aac757cc4a741a6278603f763cf` |
| digest | 0.10.7 | MIT OR Apache-2.0 | `9ed9a281f7bc9b7576e61468ba615a66a5c8cfdff42420a70aa82701a3b1e292` |
| equivalent | 1.0.3 | Apache-2.0 OR MIT | `00d174d5400e5e8fd687ad1049e2f578285fa914201b1af7e8b112a4546bd826` |
| find-msvc-tools | 0.1.18 | MIT OR Apache-2.0 | `4bdf85a5bc8b49a7a104626cda0d7687a65acf630529b5486b88f92a0d1160c1` |
| foldhash | 0.2.0 | Zlib | `77ce24cb58228fbb8aa041425bb1050850ac19177686ea6e0f41a70416f56fdb` |
| gaseq-app | 0.1.0 | BSD-3-Clause（工作区） | `工作区源码` |
| gaseq-backend-cantera | 0.1.0 | BSD-3-Clause（工作区） | `工作区源码` |
| gaseq-domain | 0.1.0 | BSD-3-Clause（工作区） | `工作区源码` |
| gaseq-shell | 0.1.0 | BSD-3-Clause（工作区） | `工作区源码` |
| gaseq-view-model | 0.1.0 | BSD-3-Clause（工作区） | `工作区源码` |
| generic-array | 0.14.7 | MIT | `85649ca51fd72272d7821adaf274ad91c288277713d9c18820d8499a7ff69e9a` |
| hashbrown | 0.17.2 | MIT OR Apache-2.0 | `735eaa21a6a5ffb2e84362faaeb90c05ba8e19797ca30428478cb6ea3a4921bc` |
| indexmap | 2.15.0 | Apache-2.0 OR MIT | `79f7d9f3c5adb32b20c91a75e49ba642d67cf8a0c3df7432e685f2bfefa14b78` |
| itoa | 1.0.19 | MIT OR Apache-2.0 | `3bd1574e617a9a6c1f8f8181bd7e841e1f20e4277607ef28945765188d6284d4` |
| libc | 0.2.191 | MIT OR Apache-2.0 | `65cd87c9a6d60536580b316ad985726104730a5151c99845f2490428ef91240a` |
| link-cplusplus | 1.0.12 | MIT OR Apache-2.0 | `7f78c730aaa7d0b9336a299029ea49f9ee53b0ed06e9202e8cb7db9bae7b8c82` |
| memchr | 2.8.4 | Unlicense OR MIT | `4566d79b1fa17cb1520b5ec00f8d8865b2121b8e2e27a6ebbac504f45d86eb36` |
| proc-macro2 | 1.0.107 | MIT OR Apache-2.0 | `985e7ec9bb745e6ce6535b544d84d6cd6f7ad8bd711c398938ae983b91a766d9` |
| quote | 1.0.47 | MIT OR Apache-2.0 | `1fbf4db142a473a8d80c26bbf18454ed458bf8d26c8219c331daecfdbd079001` |
| scratch | 1.0.9 | MIT OR Apache-2.0 | `d68f2ec51b097e4c1a75b681a8bec621909b5e91f15bb7b840c4f2f7b01148b2` |
| serde | 1.0.230 | MIT OR Apache-2.0 | `8437a8b4601ee770ce0c773480d21c760ee62f8fd64acfa662c4ab70a984f7a9` |
| serde_core | 1.0.230 | MIT OR Apache-2.0 | `10d1b8f4d9b0d838d1d99669695e4f1624eee663c864b8082bf19e9ee97d9d28` |
| serde_derive | 1.0.230 | MIT OR Apache-2.0 | `b0ae7ca74a3d1f19b1f0505dd53c9be96d8f4b54175516764124da7422cfb85e` |
| serde_json | 1.0.157 | MIT OR Apache-2.0 | `debc07d7854b58dfc9e9b75c1ed833dbc8fa7e5a1458fc0c7e33d217567eb9cc` |
| sha2 | 0.10.9 | MIT OR Apache-2.0 | `a7507d819769d01a365ab707794a4084392c824f54a7a6a7862f8c3d0892b283` |
| shlex | 1.3.0 | MIT OR Apache-2.0 | `0fda2ff0d084019ba4d7c6f371c95d8fd75ce3524c3cb8fb653a3023f6323e64` |
| strsim | 0.11.1 | MIT | `7da8b5736845d9f2fcb837ea5d9e2628564b3b043a70948a3f0b778838c5fb4f` |
| syn | 2.0.119 | MIT OR Apache-2.0 | `872831b642d1a07999a962a351ed35b955ea2cfc8f3862091e2a240a84f17297` |
| syn | 3.0.10 | MIT OR Apache-2.0 | `4ae9ccbea3a7b0b09443036490c8f34a8b1b760fd345e5c0dae0aac718faea79` |
| termcolor | 1.4.1 | Unlicense OR MIT | `06794f8f6c5c898b3275aebefa6b8a1cb24cd2c6c79397ab15774837a0bc5755` |
| typenum | 1.20.1 | MIT OR Apache-2.0 | `b6f5e870be6c3b371b77fe0ee0bafb859fa4964b4404c27de1d380043c4dda20` |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | `a2c754d6c33795a1c324727428e5a7dedb5b06195f9890bdbcba760d3e246563` |
| unicode-width | 0.2.3 | MIT OR Apache-2.0 | `ca718471876992059f251e33aafc334346ada08042b7661dd1fe313a9bced557` |
| version_check | 0.9.5 | MIT/Apache-2.0 | `0b928f33d975fc6ad9f86c8f283853ad26bdd5b10b7f1542aa2fa15e2289105a` |
| winapi-util | 0.1.11 | Unlicense OR MIT | `c2a7b1c03c876122aa43f3020e6c3c3ee5c05081c9a00739faf7503aeba10d22` |
| windows-link | 0.2.1 | MIT OR Apache-2.0 | `f0805222e57f7521d6a62e36fa9163bc891acd422f971defe97d64e70d0a4fe5` |
| windows-sys | 0.61.2 | MIT OR Apache-2.0 | `ae137229bcbd6cdf0f7b80a31df61766145077ddf49416a728b02cb3921ff3fc` |
| zmij | 1.0.23 | MIT | `29666d0abbfad1e3dc4dcf6144730dd3a3ab225bbbdac83319345b1b44ccfc1b` |

## 待复核义务

- HOLD · VC/UCRT。冒烟使用 System32 的已安装运行时。发布需复核适用 VS 授权、对应架构与 REDIST 清单，然后决定发布布局。[Microsoft Visual C++ 再分发](https://learn.microsoft.com/en-us/cpp/windows/redistributing-visual-cpp-files?view=msvc-170)
- HOLD · dbgeng.dll。Windows 当前通过 System32 提供。需核对受支持 Windows 镜像的可用性及是否有权附带所选调试组件。
- HOLD · HDF5、OpenBLAS/LAPACK、SUNDIALS、OpenSSL/ICU 等。逐包复核附带文本、版本、传递组件、版权声明与通知。包字段提供索引，发布需逐件签收。
- HOLD · Rust。核对最终嵌入依赖、链接方式、可选许可选项以及第三方通知及必要的源码义务。
