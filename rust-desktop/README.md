# EM Use · Rust 桌面版

版本 **0.5.12**。独立项目目录，原项目保留作 Electron 对照基线。

使用 **Rust + Tauri 2 原生层，Vue + Canvas 渲染层**。窗口、托盘、凭据库、网络查询、持久化和更新均在 Rust 中实现；原有六只桌宠的抠色、动作状态机、帧节奏、CSS 和共享窗口手势保留。另新增第七只「肥嘟嘟」，支持五档额度姿态、七种陪伴互动和六种独立配色，见 [角色方案与验证](docs/feidudu.md)。第八只「水墨小狐」支持分层摆尾与眨眼待机、四档额度姿态、五种互动和三种墨色，见 [小狐狸方案与验证](docs/ink-fox.md)。第九只「破产招财猫」支持四档额度姿态、十二种关节动画互动、自动日常动作和四套完整服装，见 [招财猫方案与验证](docs/lucky-cat.md)。第十只「摸鱼小恐龙」支持五档额度姿态、十二种角色互动（含随机拍翼飞行、刷手机等五种日常动画）和四种独立配色，见 [小恐龙方案与验证](docs/dinosaur.md)。第十一只「斯卡蒂 · 月汐」支持御姐 / 萝莉双形态、各六套独立衣装、六件待机常驻武器及专属技能动效、十六种互动和夜影黑猫，见 [月汐方案与验证](docs/skadi.md)。运行时图集使用无损 WebP，转换时逐像素校验解码后的 RGBA。原始素材保留在仓库根目录作为对照。

新增「桌角神射手」：额度降低后站位后退，支持拖球 / 键盘投篮、十球结算、球衣与日夜。源码、浏览器及原生验证边界见 [投篮桌宠方案与验收](docs/basketball-pet.md)。

新增「纸箱寄居蟹」：三套住处与 Codex 觉醒造型、配件、敲门、试住、逗钳和休息，见 [接入与验证](docs/design/hermit-crab-v1/implementation.md)。

新增「额度变装小人」：四档额度形象、角色互动与觉醒服装，见 [角色方案](docs/modelmuse-pet.md)。

Codex 窗口动效默认开启，在 Codex 窗口播放紫龙召唤或翡翠觉醒开屏，可在「桌面偏好」切换主题或关闭。托盘支持重播和停止。

## 开发和验证

```sh
cd rust-desktop
npm ci
npm run desktop                 # 本地开发运行，不生成安装包
npm test                        # 85 个原有测试 + 发布目录测试
npm run build                   # 仅编译前端资源
npm run verify:parity            # 对照绘制/手势逻辑及已验证素材哈希
python3 -m pip install Pillow==11.3.0
npm run verify:assets            # 逐张解码并比较 RGBA 像素
cargo test --locked --manifest-path src-tauri/Cargo.toml
```

只在 GitHub Actions 构建分发安装包。根目录 `.github/workflows/build.yml` 已切换为 Rust 项目，不再打包 Electron。

## 版本和发布

需要单独交付前端时，在推送到 `main` 的最后一条提交说明中加入 `[frontend-only]`。GitHub Actions 会运行校验，将 `dist/` 上传为 `EM-Use-frontend`，并跳过原生安装包任务。

当前发布仓库：[nalapawo654-gif/em-use](https://github.com/nalapawo654-gif/em-use)。0.4.9 加入完整图文阅读、私聊联系人搜索与限时自动回复、会话直达，优化消息读取速度并修复已查看提醒残留；更新提示展示逐版本说明。0.4.8 合并同一会话的连续消息气泡，Mac 改为手动检查和下载 DMG，补齐基础应用签名与打包校验；Windows 更新方式保持不变。0.4.7 为全部 11 只桌宠加入本机咚咚当日日程、专属日历物料和会前提醒，并改进会话消息标题及内置登录入口。0.4.6 修正 Windows 消息卡片短暂失焦即关闭的问题，并显示窗口打开失败原因、支持重试。0.4.5 改进独立消息气泡、客户端唤起及道具随角色姿态融合。0.4.4 新增 11 只桌宠的咚咚消息提醒、独立消息账户、自动检查版本及专属更新提示，并更新 11 只桌宠说明页。0.4.3 纳入五只新桌宠、角色动画与装扮，并将所有桌宠末档形态统一为剩余 ≤15% 触发。0.4.2 首次将咚咚自动登录、手动账户切换与启动默认选择纳入正式版本；0.4.1 安装包不含这套功能。

```sh
npm run version:set -- 0.4.8
```

该命令同步 `package.json`、`package-lock.json`、`Cargo.toml`、`Cargo.lock`、`tauri.conf.json`。CI 检查这些版本一致，稳定发布的标签必须是对应的 `v0.4.8`。提交版本变更后推送标签，即可触发完整发布。

普通 main / PR / 手动工作流构建用于验证；推送 `v*` 标签生成静态站点发布包。平台分别在原生 Runner 编译：Windows x64（NSIS `.exe`）、macOS ARM64（仅 `.dmg` 手动安装包）。本机不生成分发安装包。Intel Mac 已停止打包。

本仓库已于 2026-09-11 配置下列 GitHub Actions 更新签名项；公钥同时固定在应用配置中，构建时会拒绝不一致的公钥，避免误换密钥：

| 类型 | 名称 | 内容 |
| --- | --- | --- |
| Actions Secret | `TAURI_SIGNING_PRIVATE_KEY` | Tauri 更新签名私钥全文 |
| Actions Secret | `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | 私钥密码；未设置密码时可不填 |
| Actions Variable | `TAURI_UPDATER_PUBLIC_KEY` | 对应公钥全文 |

迁移到另一个新仓库且尚无更新签名密钥时，可在安全目录运行 `npm run tauri -- signer generate -w /绝对路径/em-use-updater.key`。私钥不要提交进仓库。每次发布必须沿用同一对密钥，否则旧客户端无法验证新版。Windows 标签构建在密钥缺失时明确失败，不生成假装可更新的发布包。普通验证构建可在无密钥时生成不带自动更新签名的安装包。

更新签名用于客户端验证安装包来源，与 Apple/Windows 系统代码签名不同。macOS 使用完整 app bundle 的 ad-hoc 签名，并在 CI 中校验 app 和 DMG 内应用的资源封印；未配置 Apple 开发者证书、公证或 Windows Authenticode。ad-hoc 签名不等于 Apple 认证，Mac 首次打开仍可能需要在系统「隐私与安全性」中允许。参见 [Tauri ad-hoc 签名说明](https://v2.tauri.app/distribute/sign/macos/#ad-hoc-signing)。

本机私钥与密码备份位于仓库根目录下被 Git 忽略的 `.local-data/release-signing/`，目录权限 0700、文件权限 0600。请单独安全备份；不要删除或公开该目录，也不要用新密钥覆盖已发行应用的密钥。

## 手动上传静态服务器

1. 下载 GitHub Actions 中 `EM-Use-v版本-static-server` Artifact，解开外层 Artifact ZIP，再解开里面的 `EM-Use-v版本-static-site.zip`。
2. 将 `em-use/releases/版本/` 完整上传到 `http://172.27.12.77:5500/` 对应网站根目录下，保留历史版本。
3. 上传 `em-use/site-assets/版本/` 页面图片、`em-use/index.html` 和根目录 `index.html` 下载页。根目录与 `/em-use/` 均可访问介绍页，链接始终指向 `/em-use/releases/版本/`。
4. **最后上传 `em-use/stable/latest.json`**，最好用临时文件重命名替换。先传大文件，再切换清单，避免更新中断。

```text
网站根目录/
├── index.html
└── em-use/
    ├── index.html
    ├── site-assets/0.4.8/
    ├── stable/latest.json
    └── releases/0.4.8/
        ├── EM-Use-0.4.8-windows-x86_64.exe
        ├── EM-Use-0.4.8-windows-x86_64.exe.sig
        ├── EM-Use-0.4.8-darwin-aarch64.dmg
        ├── SHA256SUMS.txt
        └── version.json
```

Windows 客户端启动 10 秒后、随后每 6 小时检查；设置和托盘可手动检查。检查地址固定为 `http://172.27.12.77:5500/em-use/stable/latest.json`。只有新版本才显示安装入口，用户点击后下载、验证签名、安装并重启。内网不通、清单缺失和签名校验失败都保留原版并显示错误。建议静态服务器对 `latest.json` 返回 `Cache-Control: no-cache`。旧版 Electron 不会自动升级到 Rust，第一次需安装 Rust 包。

macOS 只在用户主动点击「检查更新」时读取同一清单的顶层 `version` / `notes`，不依赖 Mac 更新包或更新签名；不启动后台检查，不下载、安装或自动重启。设置和桌宠来信的「前往下载」打开固定下载页，下载对应芯片的 DMG 后手动退出并替换应用。`latest.json.platforms` 仅包含 Windows；已安装的旧 Mac 客户端需要通过下载页手动升级到此版本。

## 迁移和边界

- Rust 应用使用独立标识 `com.wantwant123.emuse.rust` 与独立数据目录，不覆盖旧版设置或读取旧版加密凭据。首次使用默认尝试连接本机咚咚账户；已有手动账户升级后保留原方式，可在设置中切换。
- 登录窗口使用临时浏览器会话，仅官方来源可提交三项 `X-Dong-*` 头；Rust 验证真实额度响应后写入系统 Keychain / Windows Credential Manager。令牌不发送给桌宠或设置窗口。
- 登录捕获采用文档启动时的 fetch / XHR 请求观察。服务工作线程、未来官方站点请求实现变更、扫码跳转兼容性需要真实登录验证；浏览器预览不能替代这一层。
- 复用 `src/windowGestures.ts`，Rust 负责屏幕工作区和 1:1 几何；轻点、5 px 拖动阈值与拖后 400 ms 点击抑制保留。
- 设置和额度通过单个共享 Rust 状态广播到桌宠/设置窗口。默认启动关闭穿透；托盘可恢复和切换穿透。
- 15 秒轮询检测唤醒与跨日，网络请求 15 秒超时、失败退避；旧响应有 generation 校验，退出不会被晚到的响应重新登录。
- 截图使用当前 DOM/Canvas 生成透明 PNG，Rust 系统保存对话框选择目的路径；不调用系统全屏截图。
- 源码、测试、浏览器、原生窗口、真实账户及实际升级验收分别记录在 [迁移验证报告](docs/verification.md) 和 [0.4.1 压缩及下载页验证](docs/release-0.4.1.md)、[0.4.2 咚咚登录发布记录](docs/release-0.4.2.md)。

参考：[Tauri 更新签名与静态清单](https://v2.tauri.app/plugin/updater/)、[WebviewWindow API](https://docs.rs/tauri/latest/tauri/webview/struct.WebviewWindow.html)、[项目桌宠基础交互规范](../docs/desktop-pet-interaction-standard.md)。

每次发布必须维护 `release-notes/<版本>.md`，CI 先检查说明存在且非空，静态发布脚本写入同版本的 `latest.json` 与 `version.json`，客户端更新来信和设置页共用这份内容。

## Codex 额度

设置 → 账户与额度 → 连接本机 Codex，可将所有桌宠的展示来源切换为 Codex。支持 macOS / Windows 原生环境，保留 AI 云平台独立连接；WSL 暂不支持。各窗口百分比、重置时间和接入 / 验收边界见 [Codex 实时额度接入](docs/codex-quota.md)。

## 连接本机 Antigravity 桌面端（macOS）

此方式跟随本机桌面 App 当前登录的 Google 账号，无需安装或运行 `agy`。

1. 登录 Antigravity 桌面 App，在 EM Use 的「设置 → 账户与额度」或托盘里选择 **Antigravity 桌面端**。
2. 首次连接时，在 macOS「系统设置 → 隐私与安全」里允许 **EM Use**。权限项在不同系统版本中名为「设备控制和数据访问」或「辅助功能」。如果更换本地构建后仍提示未授权，可在该权限页重新添加当前使用的 EM Use.app，再回到桌宠点「刷新桌面端额度」。
3. EM Use 从 Antigravity 的「Settings → Models」读取同一页显示的邮箱、套餐、各模型组的 5 小时和每周剩余比例。设置中的「桌宠显示」可指定一个窗口。「最近读取」记录 EM Use 读取桌面界面的时间，重置时间由界面的倒计时换算，标记为约数。

Mac 解锁且 Antigravity 的窗口在后台时，EM Use 约每两分钟尝试打开模型设置、读取并返回。你在 Antigravity 前台工作时，自动同步会等待，已打开的 Models 页面可直接读取。「刷新桌面端额度」允许 EM Use 临时打开该面板。如果正在编辑其他设置，请先返回对话或自行打开 Models。桌面来源的账号与额度仅保留在内存。已验证 Antigravity 2.35.2 与 2.36.0 的英文界面。模型额度可能晚于账户出现，首次读取时桌宠会显示「等待模型额度」。已有同一账户的近期读数时，等待期间会显示上次的百分比和读取时间。[Google 桌面设置](https://antigravity.google/docs/settings/)

2026-11-27 在 macOS 真实账户上复验了后台读取。普通对话打开时，原生读取器取得了当前账号、套餐和四项剩余额度，数值与 Models 页面一致。读取后独立核对了设置面板已关闭、会话标识与标题一致、输入框可见。

## 连接 Antigravity CLI

1. 在 EM Use 的「设置 → 账户与额度」或托盘的「额度来源」选择 **Antigravity CLI**。
2. 启动或重新打开已登录的 Antigravity CLI（`agy`）。在 CLI 中输入 `/usage` 可刷新模型额度。EM Use 每 15 秒读取最近一次本地上报，也可以在设置中点「读取最新样本」。仅打开 Antigravity 桌面 App 时，EM Use 会等待 CLI 提供数据。
3. 设置中可查看账号邮箱、套餐、各分组的剩余量和重置时间。「桌宠显示」默认采用有百分比的启用分组中的最低值，也可指定一个窗口，例如 Gemini 的 5 小时额度。样本超过 3 分钟或已达到分组重置时间会标记待更新，超过 24 小时会清空显示。
4. 选择「断开并切回 AI 云平台」会清除本次本地快照和 EM Use 的导出命令。原有云平台账户可以继续使用。

联动使用官方 CLI 的状态栏或标题回调，只保存最近上报的账号和额度字段。有自定义状态栏时使用空闲的标题入口，将终端标题显示为 Antigravity。两个入口都已配置时，设置页会说明原因。 [Google CLI 状态栏与数据字段](https://antigravity.google/docs/cli/statusline/) · [Google 模型额度命令](https://antigravity.google/docs/cli/commands/usage/)
