# Codex 账号测评

[![最新稳定版](https://img.shields.io/github/v/release/vioira/cpr-codex-iq)](https://github.com/vioira/cpr-codex-iq/releases/latest)
[![GitHub Actions](https://github.com/vioira/cpr-codex-iq/actions/workflows/build.yml/badge.svg)](https://github.com/vioira/cpr-codex-iq/actions/workflows/build.yml)

适用于 [codex-proxy-rs](https://github.com/zyycn/codex-proxy-rs) 的独立插件。直接在管理台挑选题目、客户端密钥、模型、推理强度与账号，按勾选顺序启动测试，最多可同时测试 5 个账号。可在不同页面或浏览器继续查看同一实例的进度。

![官方管理台中的测评页，使用模拟账号和测试数据](docs/desktop.png)

图中两个模拟账号正在并行测试，另一个账号正在排队。列表右侧的编号是下一批的启动顺序。每次成功构建还提供深色模式、手机布局、批量确认和各类结果详情的截图。

## 下载和安装

请先按 **CPR 服务端版本** 选包。宿主和插件须使用相同的 RPC 协议。

| CPR 版本 | 插件版本 | RPC 协议 |
| --- | --- | --- |
| [3.70.0](https://github.com/zyycn/codex-proxy-rs/releases/tag/v3.70.0) | [v0.1.8](https://github.com/vioira/cpr-codex-iq/releases/tag/v0.1.8) | 9 |
| 3.67.0 至 3.69.0 | [v0.1.7](https://github.com/vioira/cpr-codex-iq/releases/tag/v0.1.7) | 7 |

**升级 CPR 后出现 `package_unloadable`** 时，请保留原配置。安装对应平台的新版包，再到 **插件详情 → 版本列表** 选择 `0.1.8` 并确认切换。若原实例已停用，切换后重新启用。切勿卸载插件或删除配置，这些操作会删除私有数据。详见[宿主的版本切换说明](https://github.com/zyycn/codex-proxy-rs/blob/v3.70.0/docs/plugins.md#版本与设置)。

打开 CPR 管理台的 **插件管理 → 安装插件**。三种方式任选其一，无需登录 GitHub。

| 安装方式 | 操作 |
| --- | --- |
| **GitHub（推荐）** | 仓库填 `vioira/cpr-codex-iq`，版本标签留空查最新稳定版，或填 `v0.1.8` 固定此版本。查询后选择对应平台的包。 |
| **URL** | 在[最新稳定版](https://github.com/vioira/cpr-codex-iq/releases/latest)的下载表中复制安装包链接，粘贴到「下载 URL」，选择「无需认证」。 |
| **上传包** | 在[最新稳定版](https://github.com/vioira/cpr-codex-iq/releases/latest)下载对应的 `.tar.gz` 并原样上传，无需解压。不要选择 GitHub 自动生成的 Source code 源码包。 |

例如，Linux x86_64 的 `v0.1.8` 固定下载地址为

```text
https://github.com/vioira/cpr-codex-iq/releases/download/v0.1.8/cpr.codex-iq-0.1.8-x86_64-unknown-linux-gnu.tar.gz
```

按 **CPR 服务端** 的系统和架构匹配文件名后缀。Docker 部署以容器为准，通常选 Linux。

| 宿主 | x86_64 / AMD64 | ARM64 / AArch64 |
| --- | --- | --- |
| Linux（glibc） | `x86_64-unknown-linux-gnu` | `aarch64-unknown-linux-gnu` |
| macOS | `x86_64-apple-darwin` | `aarch64-apple-darwin` |
| Windows | `x86_64-pc-windows-msvc` | `aarch64-pc-windows-msvc` |

点击「下一步」，核对插件 ID `cpr.codex-iq`、版本、平台和 SHA-256。同一 Release 的 `checksums.txt` 中，文件名左侧的 64 位十六进制摘要可填入「校验摘要」。插件以宿主身份运行（`trustedProcess`），只在信任来源后确认安装。

v0.1.8 要求 CPR `>=3.70.0, <4.0.0` 且支持 RPC 9 和管理页桥接 v2。首次安装后打开 **Codex 账号测评**，使用宿主已配置的客户端密钥及 OpenAI 账号，无需额外服务或明文密钥。

已使用旧 Actions 测试包 `1.0.x` 的用户请手动安装并在版本列表确认切换到 `0.1.8`。若从上传包改用 GitHub，请先在插件详情中修改下载来源。

## 使用

- 首页标题下方显示当前安装的插件版本。点击 GitHub 链接，在管理台确认后打开项目仓库。
- 选择题目后可先展开题面。模型列表与账号范围来自宿主，推理强度选「模型默认」时不发送额外的强度参数。可选项的实际支持取决于模型与上游。
- 选择「持续推理 · persistent」前，请确认模型和上游支持[持续推理](https://developers.openai.com/api/docs/guides/persistent-reasoning)（如 GPT-6.3 Astra）。插件按 Responses API 要求启用 `clock` 工具，设置 `reasoning.experimental.persistent.deadline` 为 `24h`，省略 `reasoning.effort`。持续推理可能消耗更多额度，插件每轮测试仍限 30 分钟。
- 在紧凑列表中按名称、邮箱或账号 ID 搜索，可切换「全部」「可选」「占用」「已选」。筛选项显示搜索范围内的数量，底部显示跨页选中的总数。桌面端可直接点击账号行的最近结果查看详情，不会改变勾选。
- 先勾选一个账号，按住 **Shift** 点击另一个账号即可按点击方向连选，自动跳过不可选的账号。按住 Shift 点击已选账号可取消该区间的勾选。每页最多 50 个账号，连选和全选均可跨页，受队列剩余容量限制。
- 单个账号可直接开始测试。批量提交前可核对完整的启动顺序、密钥和预计请求数。**真实测试会消耗所选账号的额度**，指纹题每个账号有三次独立请求，其余各一次。庞贝题需要模型支持图片输入。
- 手机上点「设置」切换密钥、模型、推理强度和并行数。点「队列与结果」查看进度和最近结果，提交成功后会自动打开队列。
- **队列并行数**可选 1 至 5，默认 1。设置保存在插件实例中，所有页面和批次共用。调高后按队列顺序补位，调低后已启动的测试继续完成。例如，5 个任务中已有 3 个运行时，将并行数从 3 调到 1，队列会等这 3 个任务全部结束，再依次启动第 4、5 个任务。指纹检测可以同时测试多个账号，每个账号内部仍依次完成三轮采样。请按密钥与上游限额选择并行数。
- 每个插件实例只有一个执行队列。排队、运行、正在停止的账号均被占用。跨页面提交若包含冲突账号会整批拒绝。请只启用一个测评实例，锁定范围不覆盖其他实例和正常代理请求。
- 可暂停后续任务、继续、取消单项、按批次停止或全部停止。停止时已发出的请求仍可能产生用量。单个失败不会阻塞后续账号。正常关闭页面不停止队列。进程异常退出后，运行和停止中的测试会标为中断，剩余队列会暂停等待确认。
- 队列最多容纳 100 个账号，保留最近 100 条记录。点击「全部记录」进入独立页面，可搜索、筛选和翻页。点击「返回测评」回到首页，保留账号搜索、筛选和勾选状态。
- 在「最近结果」或「全部记录」中点击单条结果，详情在弹框中打开。正文可独立滚动，底部左右箭头始终在同一位置。切换后从新报告顶部开始阅读，筛选后只切换匹配的记录。按 Esc 或点击关闭按钮返回原来的页面，保留当前筛选和页码。
- 详情可查看每轮正文、实际返回的模型名、用时和用量，支持复制回答和复用配置。用量缺失会显示为未知。「复制摘要」包含符合筛选条件的所有页，不含回答正文。

## 题目和评分

| 题目 | 如何读结果 |
| --- | --- |
| 糖果题 | 提取明确的最终数值并与 21 比对。正确性标签只评价数值，证明可在详情人工复核。 |
| 指纹检测 | 按 [Dubias](https://github.com/Ikaleio/dubias) 的方式随机生成三道多语言题目，分别要求从 1 到 355 中选取 292 至 332 个整数，每轮数量不同。插件后端使用随包发布的检测器离线排名。 |
| 画鹈鹕 | 要求生成骑自行车的鹈鹕 SVG。详情使用隔离的图片预览，支持暂停和查看源码。请人工判断结构与运动质量。 |
| 庞贝 | 内置「花园壁画」（默认）和「RP040 v3」两张题图，在测试设置中切换。按无向邻接边计算 F1，详情列出命中、漏报和多报。两个版本请分开比较。 |

选择 **庞贝 → 题图 → RP040 v3** 后即可测试，无需上传图片。点击「查看题目」或打开结果详情可查看、放大题图。RP040 v3 沿用[评测数据](https://codexradar.com/data/pompeii-rp040-comparison.json)中的评分规则，CD、DF、EI 三对争议边不计入得分。[查看报告示例（模拟数据）](docs/rp040.png)

RP040 v3 题图的壁画碎片来自 [RePAIR 数据集](https://zenodo.org/records/15800029)。题图经授权随本仓库和插件安装包分发，适用单独授权。测试会把题图发送给所选上游，请确认使用范围。

### 如何读指纹报告

每轮单独发送请求，不携带上一轮上下文。开始前展示示例，报告中可查看实际题面。Dubias 提取回答中最长的一段整数序列，每轮至少需要 80 个范围内的数，并达到请求数量的 55%。超出请求数量的部分不参与排名。

- 三轮有效且通过序列检查时，展示参考库前三名及库内校准概率。库外模型也可能得到高分，结果不能证明上游身份。
- 只有一两轮有效时，仅展示初步排名和分数。序列特征异常或没有有效样本时不排名。旧版报告仍可查看原始回答。
- 每轮最多保留 48 KiB 的 JSON 转义正文。超过上限会标注截断，插件继续读取到流结束并收集用量。手动取消和单轮 30 分钟超时仍会中止请求。上游失败时报告注明轮次，已正常结束的采样仍可分析，不会自动重发。

## 构建和数据

首页大标题由 CPR 管理台绘制。标准管理台使用标题下方的仓库链接。自行构建 CPR v3.70.0 时，可在宿主源码根目录用 `git apply` 应用[标题链接补丁](scripts/cpr-title-link.patch)，再构建并部署宿主前端。此时点击大标题即可打开仓库确认框，插件会自动隐藏下方的重复链接。

发布稳定版时，同步更新 `plugin.json`、`backend/Cargo.toml`、前端和测试包的版本及锁文件，提交后推送对应的 `vX.Y.Z` 标签。可在 `docs/releases/vX.Y.Z.md` 中编写更新说明，发布时会自动添加到下载表之前。普通分支构建、PR 和手动运行仅做构建与验收。标签构建通过后自动发布六个独立安装包及 `checksums.txt`，再用两个全新的 Linux x64 宿主分别从 URL 和 GitHub 安装并运行集成测试。

[GitHub Actions](.github/workflows/build.yml) 负责构建管理页和六种原生二进制，运行测试并生成安装包。SDK 和打包工具共用 `backend/Cargo.toml` 中固定的宿主提交，对应 [v3.70.0](https://github.com/zyycn/codex-proxy-rs/tree/v3.70.0)。使用[官方打包工具](https://github.com/zyycn/codex-proxy-rs/blob/v3.70.0/backend/apps/plugin-cli/README.md)，构建时用[小补丁](scripts/plugin-cli-platforms.patch) 补齐 Intel Mac 和 Windows 两个架构的目标映射。校验步骤逐个检查 ELF、Mach-O 或 PE 文件头、协议版本、入口、清单和文件摘要。

为避免等待 Apple 芯片运行器阻塞发布，常规构建在 Intel Mac 上交叉编译 macOS ARM64 插件和测试程序。其余五个平台运行各自的原生测试。需要在 Apple 芯片上运行测试时，手动触发 **Build plugin** 并勾选 `native_macos_arm64`。

打包后，同一次工作流会启动临时 PostgreSQL、Redis 和校验过 SHA-256 的官方 Linux x64 宿主。测试使用六个虚拟账号与回环地址上的模拟 Responses 服务，对安装、账号固定、队列操作和 Chrome 中的真实管理页进行验收。可在同一次运行的 **ui-screenshots** 中查看不同主题和屏幕尺寸的截图。测试数据只用于验证功能，不能用于比较模型能力。

后端通过[官方 SDK](https://github.com/zyycn/codex-proxy-rs/tree/v3.70.0/backend/crates/gateway-plugin/sdk) 调用宿主模型和状态接口。账号与密钥均以宿主 ID 选择，插件不读取明文凭据。队列与报告包含账号名称、模型输出和请求标识，保存在宿主的插件状态中。只有受信任的管理员应能访问测评页。无需向第三方指纹服务上传数据。

依赖和素材来源见 [NOTICE](NOTICE)。插件主体采用 [Apache-2.0](LICENSE)，Dubias 代码与参考库采用 [MIT](assets/Dubias-LICENSE)，固定版本与数据来源见[离线评分说明](backend/vendor/dubias/README.md)。
