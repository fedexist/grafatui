# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
## [0.1.21] - 2026-12-31

### ⛰️  Features

- Honor Grafana query variable sorting in Classic and V2 dashboards ([de4a352](https://github.com/fedexist/grafatui/commit/de4a352d47a373837bfadd38f7d402fc773af984))

### 📚 Documentation

- Add Terminal Index badge ([db390fe](https://github.com/fedexist/grafatui/commit/db390fe541081b57df3ce25bbc8dd703dc848880))
- Align roadmap, compatibility guide and README with v0.1.20 ([47eea01](https://github.com/fedexist/grafatui/commit/47eea016da29d6397748e646c81f5ec114ed0868))


## [0.1.20] - 2026-12-16

### ⛰️  Features

- Apply inclusive Grafana range mappings in declaration order ([d70bef3](https://github.com/fedexist/grafatui/commit/d70bef3376411051e7fa5ad45962a3ebe96c2ee4))
- Pick dashboard variables and refresh dependent queries ([f8aef31](https://github.com/fedexist/grafatui/commit/f8aef31e96994d9affae0015612e03a2f3cf0104))

### 🐛 Bug Fixes

- Keep recording artifacts out of crate publishing ([5402fe3](https://github.com/fedexist/grafatui/commit/5402fe3bf1c9b21d0f7133cb21c2702fb1328b5d))
- Preserve Grafana bit, byte and binary unit scales ([af0b8f6](https://github.com/fedexist/grafatui/commit/af0b8f676e4a67592b51fbffa5c0f6659f23e4ec))
- Refresh variable options while the picker is open ([766dd55](https://github.com/fedexist/grafatui/commit/766dd552f28ca9f86fc9dffb0b27368b7fba06c1))

### 📚 Documentation

- Add Terminal Trove badge and embed a local demo GIF ([2db6b0b](https://github.com/fedexist/grafatui/commit/2db6b0beff1404075332cf2c68145a758e1d47ec))
- Align roadmap and Grafana compatibility with v0.1.19 ([bf3d776](https://github.com/fedexist/grafatui/commit/bf3d776a6a4d18edd2d5d154acbcfa4b724a6076))
- Refresh README with theme-aware Grafatui logos and a recorded dashboard demo ([a4a16bb](https://github.com/fedexist/grafatui/commit/a4a16bb3711fcf4751857d1a6226ec6e46199fde))
- Describe data and duration unit formatting ([160df4e](https://github.com/fedexist/grafatui/commit/160df4e93bf1e5858d6c81d6092beaf23c2bf83e))
- Mark unit changes as unreleased and explain scaled values ([2534fd8](https://github.com/fedexist/grafatui/commit/2534fd898b6339e3660e05799ccb5482e2a9a2ed))
- Explain range mapping bounds and precedence ([ecc945b](https://github.com/fedexist/grafatui/commit/ecc945b41f3cd223ebfb11aa22390005305dedde))
- Explain how Grafatui handles overlapping ranges ([9ac9f06](https://github.com/fedexist/grafatui/commit/9ac9f0647a020f0a7cafd80c532dcaf793eb4081))
- Explain variable selection, query formatting and refresh ownership ([a78970d](https://github.com/fedexist/grafatui/commit/a78970d57f8e641a53fa5d8a7da557a6ba6737ea))
- Add the variable picker shortcut to the quick start ([8953c69](https://github.com/fedexist/grafatui/commit/8953c698e97d414ceb909016a8df9670805be018))
- Walk readers through inspecting a spike and checking Grafana imports ([6899150](https://github.com/fedexist/grafatui/commit/6899150ddafcfe02721b2a2b58045a96cd9a2147))
- Add a scannable feature list before the dashboard walkthrough ([7fd3a66](https://github.com/fedexist/grafatui/commit/7fd3a661756523950dfd0e893c1e76e43ad657d8))
- Use action verbs in the feature list ([829ce19](https://github.com/fedexist/grafatui/commit/829ce19b766eaad8d6301cd2552b4595118ef5e9))
- Organize Grafana compatibility by import outcome and dashboard feature ([7ca7110](https://github.com/fedexist/grafatui/commit/7ca7110ff0023cbbb9bd7603a0c0401efd5ee380))


## [0.1.19] - 2026-12-01

### ⛰️  Features

- Parse Grafana display-name templates ([22058dc](https://github.com/fedexist/grafatui/commit/22058dcfd6ad044ef41162f41f9fcad22852c479))
- Import Grafana display-name defaults ([8697b6e](https://github.com/fedexist/grafatui/commit/8697b6e509576231d7d1770eb35afbb67ce050c1))
- Keep display labels separate from series identity ([b0a671b](https://github.com/fedexist/grafatui/commit/b0a671bb22498bf646e3466d8bbdb364d51fa0c8))
- Show imported display names in TUI and exports ([aed2761](https://github.com/fedexist/grafatui/commit/aed27612cd1bbf70946f8f6811d222ca1d8845ab))

### 🐛 Bug Fixes

- Show configured display name in stat panels ([30c3c94](https://github.com/fedexist/grafatui/commit/30c3c9477db0d39da29c8fe5594aa025c3313783))

### 📚 Documentation

- Refresh roadmap for released 0.1.18 and proposed 0.1.19 ([acfbd05](https://github.com/fedexist/grafatui/commit/acfbd05503c6e75924530ad7f1134c4fee45aeb4))
- Explain architecture in a contributor appendix ([bbbf829](https://github.com/fedexist/grafatui/commit/bbbf829db048733724204ca532e6199b6b78fc54))

### 🚜 Refactor

- Separate dashboard domain, application, and runtime layers ([e5faeb8](https://github.com/fedexist/grafatui/commit/e5faeb8c175d1d1ed575877e8dac1068fce225c5))

### ⚙️ Miscellaneous Tasks

- Add architectural development directives ([e378fd8](https://github.com/fedexist/grafatui/commit/e378fd8bfe82bdf18bd110f68eac52699b0818a8))


## [0.1.18] - 2026-10-22

### ⛰️  Features

- **cli:** Accept multiple dashboard files ([cd8f49b](https://github.com/fedexist/grafatui/commit/cd8f49b474c3d7d4e2ea1f9bac68bfdb33cc882f))
- Add concurrent multi-dashboard tabs ([e95e9aa](https://github.com/fedexist/grafatui/commit/e95e9aaceff3de9df00a80bb862edbbd8e1eedfd))
- **grafana:** Apply single reduceOptions calculation to summary panels ([baf6206](https://github.com/fedexist/grafatui/commit/baf6206ac0262a6f44d096cc4f6c4bff27bda6ec))

### 🐛 Bug Fixes

- **gauge:** Show no-value for null samples ([b3122ce](https://github.com/fedexist/grafatui/commit/b3122ceecbe81bdf781af4fbdc3e65c330105d40))

### 🧪 Testing

- Verify reduced summary values in TUI and exports ([eb1b5f7](https://github.com/fedexist/grafatui/commit/eb1b5f79465ae456023959f2f14a1a6edc22c2ec))


## [0.1.17] - 2026-10-13

### ⛰️  Features

- **grafana:** Support exact value mappings ([0b93345](https://github.com/fedexist/grafatui/commit/0b93345fad026f12cba3545e7e466783ec7f649f))

### 📚 Documentation

- Document exact value mapping support ([b7c2c72](https://github.com/fedexist/grafatui/commit/b7c2c72e3e7292b55ac6504fb3d21825528e458b))


## [0.1.16] - 2026-10-12

### ⛰️  Features

- **variables:** Honor Grafana refresh semantics ([43ddc34](https://github.com/fedexist/grafatui/commit/43ddc34ad23c367d3043433c7cc28bff7616c095))

### 📚 Documentation

- Explain variable refresh behavior ([11fa5bb](https://github.com/fedexist/grafatui/commit/11fa5bbbd8de5ee51d432f095b1aea44fa8ee71a))


## [0.1.15] - 2026-10-12

### ⛰️  Features

- **prom:** Support private CAs and mTLS ([cfe04e4](https://github.com/fedexist/grafatui/commit/cfe04e4ef494c05191a5149d46e92d75529a3397))

### 🐛 Bug Fixes

- **query:** Preserve last-good data and diagnostics ([b834b3c](https://github.com/fedexist/grafatui/commit/b834b3c977af30e19ffb91263db33923aacdb08f))
- **prom:** Reject TLS downgrade redirects ([0ddccca](https://github.com/fedexist/grafatui/commit/0ddccca6a8cff865ee27dd6aa5fee9dd6a81e07d))

### 📚 Documentation

- Explain stale query diagnostics ([837f4a1](https://github.com/fedexist/grafatui/commit/837f4a1f9818696c40af10dcb81a03d6d584c618))
- Define focused post-0.1.14 roadmap ([a349715](https://github.com/fedexist/grafatui/commit/a3497153a0e5050784004d7a9ab5ab36b8ccd2de))
- Explain secure Prometheus connections ([9f02d38](https://github.com/fedexist/grafatui/commit/9f02d389c39af3bd481bcfd13c9eac6febaa7b5d))


## [0.1.14] - 2026-10-07

### ⛰️  Features

- Accept Grafana V2 resource YAML ([19012f3](https://github.com/fedexist/grafatui/commit/19012f354b4dbcc2cb36cc4faa720579ecfdbc54))

### 🐛 Bug Fixes

- Harden Grafana V2 import against real exports ([6ad75a7](https://github.com/fedexist/grafatui/commit/6ad75a7f9ba1da984179aa30282740504b284d98))
- Keep YAML import compatibility boundary ([a4bde2d](https://github.com/fedexist/grafatui/commit/a4bde2d7212bece7582b0cb0b1215f04178e2c50))
- Harden the Prometheus client against leaks and cancellation ([94717a8](https://github.com/fedexist/grafatui/commit/94717a82ffd2077f00c2f53d9a8a7136fcf1f765))
- Avoid retrying permanent Prometheus failures ([cd99c80](https://github.com/fedexist/grafatui/commit/cd99c8076446846f795dcbde51f9d21bc6d1d705))
- **query:** Scale the range query step with the time range ([a407343](https://github.com/fedexist/grafatui/commit/a407343d331b26e74601edfb3eb9dbc3369f3b85))
- Preserve explicit query step semantics ([b81aed5](https://github.com/fedexist/grafatui/commit/b81aed5bec181ccc630dfc2e7b03d7894b7e0f58))
- **query:** Key in-flight range queries by millisecond step ([34244a5](https://github.com/fedexist/grafatui/commit/34244a5a66d1d910ad9f74229bbdbec375a66854))
- Restore the terminal and survive export failures ([a289c00](https://github.com/fedexist/grafatui/commit/a289c0004b2e56adbd69e6d15780fb90e3b2668d))
- Contain annotation command processes and bound file sources ([a1bdbe7](https://github.com/fedexist/grafatui/commit/a1bdbe75293474ac451f3d8194ddd2475199237c))
- Shut down cleanly on SIGTERM and SIGHUP ([c97942f](https://github.com/fedexist/grafatui/commit/c97942f48c93898f63f703b9efb3266f8a585d0b))

### 📚 Documentation

- Design focused fork hardening for v0.1.14 ([7b0dcc4](https://github.com/fedexist/grafatui/commit/7b0dcc4fd665c8f65784039847852c784885ecc3))
- Bound Prometheus retry hardening scope ([245336b](https://github.com/fedexist/grafatui/commit/245336b2d11b36f4dcd08e2e5d53240dc84715e9))
- Plan focused fork hardening for v0.1.14 ([3a891a9](https://github.com/fedexist/grafatui/commit/3a891a9f56a3dbb112b5367fab998eeca403af47))
- Note V2 YAML support in the quick start ([86c5e6f](https://github.com/fedexist/grafatui/commit/86c5e6f5efaa77cd941d701ba1353103ccd1cc0b))
- Prepare focused hardening release ([e6e910f](https://github.com/fedexist/grafatui/commit/e6e910ff4853775bb1da05654021a16cdd4c8e23))

### 🎨 Styling

- Format annotation hardening ([5cc5ba8](https://github.com/fedexist/grafatui/commit/5cc5ba811fc917f130b9a72d46e47f6b57802a6e))

### 🧪 Testing

- Retain annotations after oversized replacement ([155de65](https://github.com/fedexist/grafatui/commit/155de6503219301c5cfd6e9501f66a53a103d689))


## [0.1.13] - 2026-10-06

### ⛰️  Features

- Import Grafana v2 rows layouts ([c979f5a](https://github.com/fedexist/grafatui/commit/c979f5ab7022cfde4ed4a85a56215267bcc538f4))
- Preserve Classic dashboard rows ([a78da80](https://github.com/fedexist/grafatui/commit/a78da807282cb67ccab8a83511c771835e4f256c))
- Make dashboard state row aware ([e9eaabb](https://github.com/fedexist/grafatui/commit/e9eaabb102699d85f536fb5bb6d85ed2677f7a3e))
- Add interactive dashboard rows ([91231d5](https://github.com/fedexist/grafatui/commit/91231d5ac48d9cea13ed9e5245601c1fa0da9d66))
- Export visible dashboard rows ([fdc1a3f](https://github.com/fedexist/grafatui/commit/fdc1a3f633a84f0cf418c9154da88192f88d851c))
- Add Grafana v2 tabs layout support ([833b677](https://github.com/fedexist/grafatui/commit/833b677614cc18f9c7fc827ddce9cbdaa22430cb))
- Establish native AutoGrid groups and responsive placement ([7312be5](https://github.com/fedexist/grafatui/commit/7312be53f90ee89a7e54d8f7b9d28263e955f068))
- Import static Grafana v2 AutoGrid layouts ([018c7ea](https://github.com/fedexist/grafatui/commit/018c7ea54a7db9470c712966354f77f7c3028b7b))
- Share wide AutoGrid geometry across TUI and exports ([23c9ba3](https://github.com/fedexist/grafatui/commit/23c9ba3124e23456e7286d547514783af6851c58))
- Retain AutoGrid fillScreen and grow row tracks ([3653a77](https://github.com/fedexist/grafatui/commit/3653a776a9d83f864339f2eed3aa8b87102ef34c))
- Integrate AutoGrid viewport filling with nested layouts ([fc1c253](https://github.com/fedexist/grafatui/commit/fc1c2536c447e6a401909808384193a64b09785d))
- Retain AutoGrid content-fit settings and measure table content ([da37757](https://github.com/fedexist/grafatui/commit/da3775754ff57973e6e3f2391d7151feddee0fa4))
- Project content-sized AutoGrid rows and reconcile data changes ([12cdbff](https://github.com/fedexist/grafatui/commit/12cdbff83257101055c6fbff4f2161eb8d499f3e))
- Export and document AutoGrid content fitting ([f1e8b4a](https://github.com/fedexist/grafatui/commit/f1e8b4a442912ca511434b0b5cd2f88a268de6fa))
- Retain AutoGrid maximum heights and measure fitted errors ([44ae238](https://github.com/fedexist/grafatui/commit/44ae238bf1eb0980020964f091e01454c5659e2e))
- Bound AutoGrid tracks and render scrollable content windows ([81b23b3](https://github.com/fedexist/grafatui/commit/81b23b30b39176ebafba18a56c64b56b0f0843ab))
- Route and reconcile AutoGrid panel body scrolling ([cf23126](https://github.com/fedexist/grafatui/commit/cf231268e5c471d4539f0864d3d4bdfc1278a8db))
- Export and document bounded AutoGrid content ([3ddd05a](https://github.com/fedexist/grafatui/commit/3ddd05aa1b9a9ad02835696f72dbec854ed574e6))
- Retain scoped variable selections and options ([e43be91](https://github.com/fedexist/grafatui/commit/e43be91f3c0568fa551d5b1f9bb2bc521abcf359))
- Reconcile scoped AutoGrid repeats ([5228710](https://github.com/fedexist/grafatui/commit/5228710256602ece129008951da92ef914b6736a))
- Evaluate AutoGrid conditional visibility ([eafd80b](https://github.com/fedexist/grafatui/commit/eafd80bbcb0ca834aca567ce403179059be0b55f))

### 🐛 Bug Fixes

- Bound AutoGrid dashboard scrolling to document extent ([5b8a4fc](https://github.com/fedexist/grafatui/commit/5b8a4fcc7f56b07ba41edb5ea431ffd7e0ab217a))
- Preserve table export value colors ([73857f2](https://github.com/fedexist/grafatui/commit/73857f2b7c2ea06eebdc084470f56a5d6a415604))
- Respect scoped activation and title overrides ([1358613](https://github.com/fedexist/grafatui/commit/1358613b966f913aa34cf0bc48e5113c7821816e))

### 📚 Documentation

- Demonstrate interactive Grafana rows ([73cfe5d](https://github.com/fedexist/grafatui/commit/73cfe5d1bbc803db5ab4a1c1ed9b8be1f5a7b814))
- Describe static AutoGrid support and remaining stages ([ac6b1b2](https://github.com/fedexist/grafatui/commit/ac6b1b2f13e21392de55c5f11271115641c9913d))
- Align import guides with static AutoGrid support ([38a3ea0](https://github.com/fedexist/grafatui/commit/38a3ea0e72ccf15fc6f6ef6d55266a8ea0a01fc7))
- Correct AutoGrid fillScreen support statement ([c1e5bdd](https://github.com/fedexist/grafatui/commit/c1e5bdd09852f7d02fdab226d3eeb84fbeb55bff))
- Correct AutoGrid supported-feature guidance ([3e7d133](https://github.com/fedexist/grafatui/commit/3e7d133f81b72512624b0ac6785448202ea9b623))

### 🚜 Refactor

- Carry dashboard layout through Grafana imports ([cf15bca](https://github.com/fedexist/grafatui/commit/cf15bcafdc82e6dc552bec5e62aaa1bf4abae324))
- Simplify completed AutoGrid integration ([05114e8](https://github.com/fedexist/grafatui/commit/05114e8a7efd2c1d71713a616e0a4e9cc7ab9c0f))

### ⚙️ Miscellaneous Tasks

- Update ratatui to 0.30.2 ([b8369ce](https://github.com/fedexist/grafatui/commit/b8369cecc0f417947b3093aaa8689a249c674989))


## [0.1.12] - 2026-08-25

### ⛰️  Features

- Add shell installer ([5508d64](https://github.com/fedexist/grafatui/commit/5508d6476aa96662612c216cc9b11f22d123a396))
- Add Ratatui TUI testing skill ([179cb34](https://github.com/fedexist/grafatui/commit/179cb347a6d23c777740088a55f5d8b298a790bf))
- Add Grafana v2 resource JSON compatibility ([350a171](https://github.com/fedexist/grafatui/commit/350a171094fe5195c6053f75984e6d5cd63baa85))

### 🐛 Bug Fixes

- Allow `release_tag` input to override the default GitHub ref for RPM asset uploads ([0d93f4f](https://github.com/fedexist/grafatui/commit/0d93f4f916959e70bfdae054f861935671e93e38))

### 📚 Documentation

- Clarify Grafana dashboard export compatibility ([facf84a](https://github.com/fedexist/grafatui/commit/facf84a39de35c8194d20de3c43c8b0c347b6aaf))
- Add Homebrew installation ([adee71d](https://github.com/fedexist/grafatui/commit/adee71d4133122a4dd503e3971231a99a8cf66c9))

### 🧪 Testing

- Include gzip in installer fixture path ([37e0867](https://github.com/fedexist/grafatui/commit/37e0867664000bdf91c98338052c062cc9c99936))
- Cover Grafana v2 dashboard rendering ([f251f38](https://github.com/fedexist/grafatui/commit/f251f38c8242887e6fcce68e0549ea43a5b161c5))


## [0.1.11] - 2026-08-12

### ⛰️  Features

- Add annotation event model ([8d860a3](https://github.com/fedexist/grafatui/commit/8d860a3b8f30b365d315d2e834434ebcdf55a6fe))
- Add annotation file source state ([8afd216](https://github.com/fedexist/grafatui/commit/8afd216eb0c6bad23eede823cb800e99e5037592))
- Configure JSONL annotations ([27007b0](https://github.com/fedexist/grafatui/commit/27007b02a1b3aa00fa8b023601c12401648dc8fc))
- Render terminal annotations ([a3226ec](https://github.com/fedexist/grafatui/commit/a3226ec3cf34cb95bd6459793528fe9f73fe21d3))
- Control annotation visibility ([b111196](https://github.com/fedexist/grafatui/commit/b1111960c1f4bbd68d69e82b41242a6e63be5eb7))
- Export annotation markers ([d012f25](https://github.com/fedexist/grafatui/commit/d012f2527b6609f1b84b1e03e38ecc08977d53b9))
- Add annotation panel title targets ([ee07715](https://github.com/fedexist/grafatui/commit/ee07715dc25d8ab8a97c91ee60d2d8b491fedb6b))
- Filter annotations by tag ([ead05ce](https://github.com/fedexist/grafatui/commit/ead05ceae1f3e618af0c8e5eea6c131f587a28e0))
- Report annotation target warnings ([244bcf2](https://github.com/fedexist/grafatui/commit/244bcf2da53fd93e45fae50731ba9a993d30505a))
- Route annotations by selected panel ([3471d7c](https://github.com/fedexist/grafatui/commit/3471d7c8c84ab64a603fecd190d331e24d2d5aff))
- Model annotation exploration modals ([9627d03](https://github.com/fedexist/grafatui/commit/9627d03542ead09e38b03af8a58f6a78cdeb186a))
- Navigate annotation clusters and tags ([b5b023d](https://github.com/fedexist/grafatui/commit/b5b023d192a79bebe82d5c2c23434a484d735fe8))
- Add annotation command configuration ([cba9ac0](https://github.com/fedexist/grafatui/commit/cba9ac08dd0ab39167471fc3f9b211242dfe3ed9))
- Define annotation command protocol ([45962b0](https://github.com/fedexist/grafatui/commit/45962b0447cf9c5d7c9614a45ba815a79fe847cb))
- Execute bounded annotation commands ([239c444](https://github.com/fedexist/grafatui/commit/239c444eb4dc1ccc6692d2206f7669eae228377d))
- Refresh annotation providers with metrics ([9649950](https://github.com/fedexist/grafatui/commit/9649950253143223d52c9ee580ae7b7f59aa3ec9))

### 🐛 Bug Fixes

- Preserve annotation timestamp precision ([f039684](https://github.com/fedexist/grafatui/commit/f039684207aa99c6b367762565a3d2db8a7ac13b))
- Complete annotation verification ([4732391](https://github.com/fedexist/grafatui/commit/47323915004d8ded36fa54e382c7193354912c9a))
- Harden annotation review edge cases ([618d479](https://github.com/fedexist/grafatui/commit/618d479b5c4e9a7c7b36ceac4dd5bb2335c995b4))
- Gate annotation strong-data mask ([3d9216e](https://github.com/fedexist/grafatui/commit/3d9216e15d25b120e6001f5e042b8873fbbe7f74))
- Propagate annotation config errors ([0bd08de](https://github.com/fedexist/grafatui/commit/0bd08dee3ba7af2a2cf8ee9b61815ca7715cba14))

### 📚 Documentation

- Explain external annotations ([37f9c5e](https://github.com/fedexist/grafatui/commit/37f9c5e2f3d3ee1e5544a4ad4b6d6b63032be966))
- Clarify annotation file behavior ([079c257](https://github.com/fedexist/grafatui/commit/079c2579e370f427161b107ec789934c8c02a76a))
- Explain richer annotation workflows ([c833510](https://github.com/fedexist/grafatui/commit/c8335104f745cb79b9d16a1e2c5713b20e221491))
- Document annotation command providers ([df2145c](https://github.com/fedexist/grafatui/commit/df2145cae161e451a841a3863a655e724b06c93f))
- Clarify annotation command source semantics ([d532081](https://github.com/fedexist/grafatui/commit/d5320816c984dd3d216eabba04e7ddb5576efaa1))

### 🚜 Refactor

- Introduce annotation provider boundary ([cfb1f9f](https://github.com/fedexist/grafatui/commit/cfb1f9fb6d9719ef2e2d24a6f52f7da578ab7ef3))

### 🧪 Testing

- Verify richer annotation exports ([0d2922a](https://github.com/fedexist/grafatui/commit/0d2922a60cf51f67445438c2314d30cf4072e760))

### ⚙️ Miscellaneous Tasks

- Update gitignore ([aa7362d](https://github.com/fedexist/grafatui/commit/aa7362d93a9ea5d901a9b8190dd996a64fcb5673))


## [0.1.10] - 2026-06-30

### ⛰️  Features

- Add graph panel options model ([6783c29](https://github.com/fedexist/grafatui/commit/6783c293e0dbb969ac1fa065b9af1f8af5089b5c))
- Import grafana timeseries options ([3f8e3ed](https://github.com/fedexist/grafatui/commit/3f8e3ed40acc396f9b05b817b6098459ac451dd6))
- Render grafana graph styles ([3ad51de](https://github.com/fedexist/grafatui/commit/3ad51de1b43f0503741f5b74b363a9de55cdb75c))
- Export grafana graph styles ([d70cd97](https://github.com/fedexist/grafatui/commit/d70cd97909a813ca493490d1f8670abd47f70cee))
- Add import diagnostics ([89914b5](https://github.com/fedexist/grafatui/commit/89914b522184e44842ede0141baf6d666e1fa03e))
- Tighten import validation ([f261547](https://github.com/fedexist/grafatui/commit/f261547426cba668e5d2aa4bfe368beabc31a794))

### 🐛 Bug Fixes

- Preserve graph overlay alignment ([89b3b3c](https://github.com/fedexist/grafatui/commit/89b3b3c2a7b78794cba0d41c4c6912fbb41438b9))
- Align graph plot bounds ([7faf165](https://github.com/fedexist/grafatui/commit/7faf165363fb237a6e1b2165f46702253d90c9b1))
- Keep graph overlays visible ([e511d30](https://github.com/fedexist/grafatui/commit/e511d30aca64e2bd8959ba21fe14eb009a0374d4))
- Harden graph style export ([8dcf1a8](https://github.com/fedexist/grafatui/commit/8dcf1a81785880e969427492c4047f3142e4623b))
- Align demo dashboard instance default ([44f7c66](https://github.com/fedexist/grafatui/commit/44f7c6698391252534f165fdb49d3f7e51ba8e93))
- Keep autogrid behind area fill ([7f619e9](https://github.com/fedexist/grafatui/commit/7f619e98f9170d80f9fd7d5a4c0fb63e41166d5f))
- Align forced graph points ([d46bcea](https://github.com/fedexist/grafatui/commit/d46bceaffe8cd98c74db6ed736916c683bb9b2f7))
- Show aligned forced graph points ([95966d6](https://github.com/fedexist/grafatui/commit/95966d6713018b55a17a341429c72a8a2a5bec96))

### 📚 Documentation

- Update rust msrv references ([efbf225](https://github.com/fedexist/grafatui/commit/efbf225ec35947c28685a2d1b3a8745fce066dcc))
- Document graph style support ([0ca3fc4](https://github.com/fedexist/grafatui/commit/0ca3fc406a0f6291d8d0026922dbdaa65a8719eb))
- Refresh graph custom compatibility ([692073f](https://github.com/fedexist/grafatui/commit/692073feabeda9e55e71eae315fc1ac33882c488))
- Refresh timeseries style coverage ([095abc5](https://github.com/fedexist/grafatui/commit/095abc504242c98dbeefe70a6e689f988c753938))

### ⚙️ Miscellaneous Tasks

- Update ratatui to 0.30.1 ([c84cd67](https://github.com/fedexist/grafatui/commit/c84cd6786407fb5baae7eb8f863223aea3792498))
- Wire panel options through constructors ([ac2519a](https://github.com/fedexist/grafatui/commit/ac2519a45ad66645c16cb4a38f93f6096a547e18))
- Ignore docs/superpowers directory in git tracking ([b1a7193](https://github.com/fedexist/grafatui/commit/b1a7193e33dec6e9af21fbe7025abb76cc7d95f7))


## [0.1.9] - 2026-06-12

### 🐛 Bug Fixes

- **graph:** Honor explicit y-axis bounds ([832afd9](https://github.com/fedexist/grafatui/commit/832afd9fcf095a194d64316153f42e77d238a938))

### 📚 Documentation

- Point contributors to user guide ([bf73a4f](https://github.com/fedexist/grafatui/commit/bf73a4fa3b05c591ddfe8836cdf0565e1764d74d))


## [0.1.8] - 2026-06-07

### ⛰️  Features

- Honor dashboard refresh interval ([3a74e15](https://github.com/fedexist/grafatui/commit/3a74e158b966d533b8d66921834624f8f0e27224))
- Dashboard refresh interval ([#50](https://github.com/fedexist/grafatui/pull/50)) ([312b890](https://github.com/fedexist/grafatui/commit/312b8908d528e9680f9c85ca6122edd34730d66c))
- Support instant target queries ([f886f84](https://github.com/fedexist/grafatui/commit/f886f845683cbf3585965d87d38c99d7a3d3fe26))

### 📚 Documentation

- Publish the user guide at [fedexist.github.io/grafatui](https://fedexist.github.io/grafatui/).
- Align roadmap with Grafana parity priorities ([b0e128d](https://github.com/fedexist/grafatui/commit/b0e128de94fa91da94c6a9b6c723ba44d21e8e41))
- Add instant query dashboard example ([2b38ded](https://github.com/fedexist/grafatui/commit/2b38ded40532fb13de39c4d09e9f6705d6cf8271))
- Add mdBook user guide ([a0feba1](https://github.com/fedexist/grafatui/commit/a0feba1e6cbe97e0d19aaab8183b3209d28e5b09))


## [0.1.7] - 2026-05-13

### ⛰️  Features

- Update recording engine with timing metadata and expand panel type rendering support ([4f6fafb](https://github.com/fedexist/grafatui/commit/4f6fafb08ce94fc35d17d668f9f412588ce1d2e6))
- Enrich recording manifest metadata ([e3e26d5](https://github.com/fedexist/grafatui/commit/e3e26d5849e8b9c0a2aafd2cb62e2e26421c03bd))

### 🐛 Bug Fixes

- Finalize recording on quit ([2c8c221](https://github.com/fedexist/grafatui/commit/2c8c221c32d5a4e0db701a5315ff6f452efda506))
- Validate recording frame limit ([203586d](https://github.com/fedexist/grafatui/commit/203586d921af6a963e03d7980d75e51bc7249373))

### 📚 Documentation

- Expand export recording guidance ([7f31e30](https://github.com/fedexist/grafatui/commit/7f31e305cbb9bf0c4126ac0b1c14d132c86c33a4))

### 🚜 Refactor

- Reorganize project structure into modules and implement event-driven app architecture ([e0a110f](https://github.com/fedexist/grafatui/commit/e0a110f3c50962dddd64d71fa7612cd2446384de))
- Modularize graph panel into sub-components for labels, thresholds, autogrid, bounds, and overlays ([0e13dde](https://github.com/fedexist/grafatui/commit/0e13ddeb831d417c948ec05c766ff80f0c39f43b))
- Extract key handling logic into a dedicated input module ([10d2c65](https://github.com/fedexist/grafatui/commit/10d2c65c2faa6d7749917b640aca7234ed113cce))
- Restrict visibility of internal state structures to crate-level ([9abadc6](https://github.com/fedexist/grafatui/commit/9abadc61a98b43fd221c8d6470b8dd3c7ab19d51))
- Route export shortcuts through input actions ([43c1c85](https://github.com/fedexist/grafatui/commit/43c1c8562b64e2cc4f7a682347ee3ddc7a5c44f7))

### 🎨 Styling

- Apply rustfmt import ordering ([90d96c5](https://github.com/fedexist/grafatui/commit/90d96c5c623ca736e7faf94cbc709542a2c3d334))

### ⚙️ Miscellaneous Tasks

- **release:** Run release automation from main ([81126e1](https://github.com/fedexist/grafatui/commit/81126e1ff02285993be5ee7ece7451df83675c94))


## [0.1.6] - 2026-04-30

### ⛰️  Features

- Implement panel navigation via PgUp/PgDn and refactor selection logic into dedicated methods ([e5c8546](https://github.com/fedexist/grafatui/commit/e5c854687d7afdcff52cdd1c32e766ed5d3900da))
- Implement adaptive time axis formatting based on range duration ([c189d77](https://github.com/fedexist/grafatui/commit/c189d77d8ab070354b750de6ace8eee9821d21bb))
- Replace label rendering logic with improved centered placement calculation and add tests ([41aa507](https://github.com/fedexist/grafatui/commit/41aa507b7b492cf24a91b09bf2b0225e2bc85933))
- Add configurable autogrid color and improve grid label rendering logic ([6b6987c](https://github.com/fedexist/grafatui/commit/6b6987c1e5404c07bf1ddd3a8d23c4094db371b0))
- Implement per-panel autogrid toggle and global runtime override ([6d517d7](https://github.com/fedexist/grafatui/commit/6d517d760a15a5934bd821d189cb9b211ba125a6))

### 🐛 Bug Fixes

- Pin UI time bounds to last refresh and optimize render loop for event-driven updates ([d248341](https://github.com/fedexist/grafatui/commit/d2483415eacd555750875c52973da800157affb1))

### 🚜 Refactor

- Update release trigger to created and improve tag resolution logic for asset and homebrew updates ([2982af8](https://github.com/fedexist/grafatui/commit/2982af8268fc88a4d4f5020ea92cc31609f13fdd))

### 📚 Documentation

- Update roadmap to v0.1.5 and promote threshold and field bounds features to completed status ([b2e6395](https://github.com/fedexist/grafatui/commit/b2e639564eea3cd936d6d404809d6cc3eefff70e))

### ⚙️ Miscellaneous Tasks

- Trigger release workflow on published event and unify tag resolution using RELEASE_TAG env variable ([b057097](https://github.com/fedexist/grafatui/commit/b05709736eac31a0194da0797956d6a525de09bd))
- Update release-assets.yml ([04d5cad](https://github.com/fedexist/grafatui/commit/04d5caddf51fab87d5703f2e6860bc82cc8556d6))


## [0.1.5] - 2026-04-24

### ⛰️  Features

- Implement dynamic panel coloring based on configurable thresholds and axis bounds ([8b8893f](https://github.com/fedexist/grafatui/commit/8b8893fa677e322b5e307b49b28740aea4288269))
- Implement support for dynamic panel thresholds and add a demo dashboard for verification ([f2b5bbe](https://github.com/fedexist/grafatui/commit/f2b5bbec09e951434c61029b44c5573035f02b0b))
- Add configurable threshold markers and styles with support for custom rendering modes ([44c5dbb](https://github.com/fedexist/grafatui/commit/44c5dbb397fb9d67b53a115ff53dffb7e1e97316))
- Add quadrant, sextant, and octant threshold markers with custom line rendering support ([9ed1ba6](https://github.com/fedexist/grafatui/commit/9ed1ba67f50e02e96e71ed9d9138876bf03c7593))
- Update default threshold marker to dashed-line ([6bd62b8](https://github.com/fedexist/grafatui/commit/6bd62b883c3874e1df853fc27f47f05e8d3fb0d8))
- Fix dashed-line threshold rendering not replacing the graph marker ([1d0d835](https://github.com/fedexist/grafatui/commit/1d0d8351ef92e65676c9f8e97c2b53196ba000ff))

### 🐛 Bug Fixes

- Fix threshold overlay rendering for graph charts, now having precedence over thresholds ([ebb805c](https://github.com/fedexist/grafatui/commit/ebb805cee3b801bcdf9110c6c96399b6d329c9ce))

### 📚 Documentation

- Add Grafana compatibility matrix and project roadmap to documentation ([3f068e0](https://github.com/fedexist/grafatui/commit/3f068e06b24e38682d4784222cbdf2f5695f74e7))
- Add threshold-marker configuration option to README documentation ([283dc73](https://github.com/fedexist/grafatui/commit/283dc73e63147cee3c5095dec6a1c4ae21cb424d))
- Add instructions for triggering a manual release to the release process documentation ([b4ddc43](https://github.com/fedexist/grafatui/commit/b4ddc432259b848f17998b55aebc9c07d89ef807))

### ⚙️ Miscellaneous Tasks

- Upgrade ratatui to 0.30.0 and update run_app trait bounds ([558b2b4](https://github.com/fedexist/grafatui/commit/558b2b45aea417a5c59b001ca2ecd705836baa0e))


## [0.1.4] - 2026-01-25

### ⛰️  Features

- Add asciicast demo and update the demo quick start command. ([b7f86e6](https://github.com/fedexist/grafatui/commit/b7f86e646c642f918af8804b1358197cbacfb8da))
- Add shell completion generation for various shells and update documentation. ([20acb0a](https://github.com/fedexist/grafatui/commit/20acb0a07b05cf0684841d46e5215776e39ef0c6))
- Add man page generation via a new CLI command and introduce Homebrew support with a new formula and automated workflow. ([26ee256](https://github.com/fedexist/grafatui/commit/26ee25645bdefcc54892a6a6a0ec18b73c861975))
- Implement automatic `.deb` and `.rpm` package generation and release for Linux x86_64. ([aaa7a44](https://github.com/fedexist/grafatui/commit/aaa7a44e958e01a2dda3f3b85fa0d73bf3452ef6))

### 🐛 Bug Fixes

- Use rustls-only TLS to remove OpenSSL system dependency ([a652ff0](https://github.com/fedexist/grafatui/commit/a652ff065c9a00c5d66114f0c965f39b4c17a6bc))


## [0.1.3] - 2026-01-06

### 🐛 Bug Fixes

- Propagate error when loading configured dashboard fails ([1f9a6e5](https://github.com/fedexist/grafatui/commit/1f9a6e5e09640f9a548427cb9be01d9dc8413d78))
- Improve error handling for config loading and HTTP client ([090ec71](https://github.com/fedexist/grafatui/commit/090ec714aaf0fa925dd9daf4e5df1bff894fa9b6))


## [0.1.2] - 2026-01-06

### 🐛 Bug Fixes

- Add path expansion for `~` in config and Grafana dashboard paths, and improve robustness for empty panels. ([394ba79](https://github.com/fedexist/grafatui/commit/394ba79ce36353157b719b2484169119099e7bbb))


## [0.1.1] - 2025-12-05

### ⛰️  Features

- Establish project governance with contribution guidelines, issue templates, and Apache-2.0 license. ([f18b74c](https://github.com/fedexist/grafatui/commit/f18b74c2dc910f1766bcd4c335e4fcf9131016f6))
- Add Apache 2.0 license header to all source files. ([55edce5](https://github.com/fedexist/grafatui/commit/55edce5bf6cbc0e08c632d8e2c149c0329414bbd))
- Add support for config file variables with minor app logic refactoring. ([d37efe5](https://github.com/fedexist/grafatui/commit/d37efe5f8ee202a2feedd1cfca0be91dca92ca0c))
- Add `step` configuration option, update demo `grafatui.toml` with new settings and `vars` ([7c3651c](https://github.com/fedexist/grafatui/commit/7c3651c9bb06ea28f222cb32bcbfbf3b3bcaecac))

### 📚 Documentation

- Update README with a quick start guide, detailed features, comprehensive installation methods, usage options, and a Grafana comparison. ([7057933](https://github.com/fedexist/grafatui/commit/7057933db24d2c3df223fb69dc417d10cfa2126f))

### ⚙️ Miscellaneous Tasks

- Add cross-platform binary release workflow ([3b226e3](https://github.com/fedexist/grafatui/commit/3b226e3318ea4645da1c53583538c31dac9c18f8))
- Cleanup CI workflows (remove debug steps and redundant files) ([250383c](https://github.com/fedexist/grafatui/commit/250383cd56049dec4d6b94e7f45b4dcf74e292c9))
- Update Cargo.toml metadata and Rust version to 1.85 ([085ce48](https://github.com/fedexist/grafatui/commit/085ce48dc094b62f8e8390f446de228dc70412b2))


## [0.1.0] - 2025-11-22

### ⛰️  Features

- Introduce concurrent panel data fetching, enhance Prometheus client with timeouts and URL building, and improve expression variable expansion. ([90c17a9](https://github.com/fedexist/grafatui/commit/90c17a95968aae05f578634dcf80c35225318132))
- Parse Grafana dashboard templating variables and legend formats, display skipped panel count, and update Prometheus port mapping. ([59303e4](https://github.com/fedexist/grafatui/commit/59303e46046aa95dfecf28657c37601551dd501f))
- Add latest series value to legend, page/home/end scrolling, and dynamic series coloring. ([d5d9deb](https://github.com/fedexist/grafatui/commit/d5d9deb6dad7e6c5249080211572df9acbafb820))
- Add CI/CD workflows and README, improve CLI argument parsing, and enhance code documentation. ([4658e99](https://github.com/fedexist/grafatui/commit/4658e9935de438cf0c8666c913bd580ef857b56f))
- Add Y-axis scaling modes, panel selection highlighting, and series visibility control with improved axis labels. ([3649504](https://github.com/fedexist/grafatui/commit/3649504bfd53d2df2ff8f44f1b6829c11a976f32))
- Implement client-side downsampling and Prometheus query caching with in-flight request deduplication. ([dd98571](https://github.com/fedexist/grafatui/commit/dd98571b87fe54d3004866afd248e6976cd1148c))
- Add configuration file loading and UI theming with multiple color schemes. ([bfd433f](https://github.com/fedexist/grafatui/commit/bfd433fee4d1c09b5f5f6438203178394fdbb3c9))
- Add Solarized Dark/Light, Gruvbox, Tokyo Night, and Catppuccin color themes and update README. ([ba18d6d](https://github.com/fedexist/grafatui/commit/ba18d6ddd7387aba2ce69913242f839a7d5a8d2b))
- Add hash-based color generation for series when the palette is insufficient, converting HSL to RGB. ([16164a3](https://github.com/fedexist/grafatui/commit/16164a3ee3ad1090dd7d0a7fd51b3fb56b6ae91a))
- Implement time panning and live mode with new keybindings, and refactor zoom controls. ([62cc92d](https://github.com/fedexist/grafatui/commit/62cc92d44d2e7a73dbbf91a9fc4738c2712f10ca))
- Add automated release process with release-plz, git-cliff, and GitHub Actions, including updated documentation. ([dc59df0](https://github.com/fedexist/grafatui/commit/dc59df0ca7aa28379a6accf2b373b8eda7ab2fd6))
- Configure detailed changelog generation with custom header, body, and commit parsers for release-plz. ([438d093](https://github.com/fedexist/grafatui/commit/438d09328ed6b5ede1ae88649cfacd7a3b7908c2))
- Add release-plz repo URL, enable GitHub releases, set PR branch prefix, and remove main branch restriction. ([70730fb](https://github.com/fedexist/grafatui/commit/70730fb58df5260bf7bd778fe47ec7d026341995))

### 🚜 Refactor

- Extract helper functions for Y-axis bounds calculation, panel data fetching, and Prometheus API requests. ([91bd5db](https://github.com/fedexist/grafatui/commit/91bd5dbcc8ae4d7e557877c4d8ba4e9d85ccca1e))
- Separate series name from value in `SeriesView` and dynamically format legend in UI ([23e78ad](https://github.com/fedexist/grafatui/commit/23e78ad3c7af520ff294a4d7def28b5e22e34b01))


<!-- generated by git-cliff -->
