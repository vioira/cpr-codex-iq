# Codex 账号测评

[![最新稳定版](https://img.shields.io/github/v/release/vioira/cpr-codex-iq)](https://github.com/vioira/cpr-codex-iq/releases/latest)
[![GitHub Actions](https://github.com/vioira/cpr-codex-iq/actions/workflows/build.yml/badge.svg)](https://github.com/vioira/cpr-codex-iq/actions/workflows/build.yml)

适用于 [codex-proxy-rs](https://github.com/zyycn/codex-proxy-rs) 的独立插件。直接在管理台挑选题目、客户端密钥、模型、推理强度与账号，按选中顺序执行。可在不同页面或浏览器继续查看同一实例的进度。

![官方管理台中的测评页，使用模拟账号和测试数据](docs/desktop.png)

图中使用模拟账号和回答。每次成功构建还提供深色模式、手机布局、批量确认和各类结果详情的截图。

## 下载和安装

打开 CPR 管理台的 **插件管理 → 安装插件**。三种方式任选其一，无需登录 GitHub。

| 安装方式 | 操作 |
| --- | --- |
| **GitHub（推荐）** | 仓库填 `vioira/cpr-codex-iq`，版本标签留空查最新稳定版，或填 `v0.1.0` 固定首版。查询后选择对应平台的包。 |
| **URL** | 在[最新稳定版](https://github.com/vioira/cpr-codex-iq/releases/latest)的下载表中复制安装包链接，粘贴到「下载 URL」，选择「无需认证」。 |
| **上传包** | 在[最新稳定版](https://github.com/vioira/cpr-codex-iq/releases/latest)下载对应的 `.tar.gz` 并原样上传，无需解压。不要选择 GitHub 自动生成的 Source code 源码包。 |

例如，Linux x86_64 的 `v0.1.0` 固定下载地址为

```text
https://github.com/vioira/cpr-codex-iq/releases/download/v0.1.0/cpr.codex-iq-0.1.0-x86_64-unknown-linux-gnu.tar.gz
```

按 **CPR 服务端** 的系统和架构匹配文件名后缀。Docker 部署以容器为准，通常选 Linux。

| 宿主 | x86_64 / AMD64 | ARM64 / AArch64 |
| --- | --- | --- |
| Linux（glibc） | `x86_64-unknown-linux-gnu` | `aarch64-unknown-linux-gnu` |
| macOS | `x86_64-apple-darwin` | `aarch64-apple-darwin` |
| Windows | `x86_64-pc-windows-msvc` | `aarch64-pc-windows-msvc` |

点击「下一步」，核对插件 ID `cpr.codex-iq`、版本、平台和 SHA-256。同一 Release 的 `checksums.txt` 中，文件名左侧的 64 位十六进制摘要可填入「校验摘要」。插件以宿主身份运行（`trustedProcess`），只在信任来源后确认安装。

适用于 CPR `>=3.67.0, <4.0.0`，使用协议 7 和管理页桥接 v2。首次安装后打开 **Codex 账号测评**，使用宿主已配置的客户端密钥及 OpenAI 账号，无需额外服务或明文密钥。

已使用旧 Actions 测试包 `1.0.x` 的用户请手动安装并在版本列表确认切换到 `0.1.0`。若从上传包改用 GitHub，请先在插件详情中修改下载来源。

## 使用

- 选择题目后可先展开题面。模型列表与账号范围来自宿主，推理强度选「模型默认」时不发送额外的强度参数。可选项的实际支持取决于模型与上游。
- 选择单个账号，或搜索、勾选多个账号。大目录分段读取，超过 50 条自动分页，筛选和全选跨页生效。批量操作会先显示顺序和请求数。**真实测试会消耗所选账号的额度**，指纹题每个账号有三次独立请求，其余各一次。庞贝题需要模型支持图片输入。
- 每个插件实例只有一个执行队列。当前账号的全部轮次结束后再处理下一个。排队、运行、正在停止的账号均被占用。跨页面提交若包含冲突账号会整批拒绝。请只启用一个测评实例，锁定范围不覆盖其他实例和正常代理请求。
- 可暂停后续任务、继续、取消单项、停止当前批次或全部停止。停止时已发出的请求仍可能产生用量。单个失败不会阻塞后续账号。正常关闭页面不停止队列。进程异常退出后，未完成的执行会标为中断，剩余队列会暂停等待确认。
- 最多排队 100 个账号，保留最近 100 条记录。详情支持查看每轮正文、实际返回的模型名、用时和可得的用量，支持复制和复用配置。用量缺失会显示为未知。历史页的「复制摘要」包含符合筛选条件的所有页，不含回答正文。

## 题目和评分

| 题目 | 如何读结果 |
| --- | --- |
| 糖果题 | 提取明确的最终数值并与 21 比对。正确性标签只评价数值，证明可在详情人工复核。 |
| 指纹检测 | 三次分别请求 309、321、337 个整数。页面按需加载随包提供的 [ModelTrace](https://github.com/xqy2006/ModelTrace) 参考库，在浏览器内计算相似度。结果受提示、版本、采样和参考库覆盖面影响，不能证明上游身份。 |
| 画鹈鹕 | 要求生成骑自行车的鹈鹕 SVG。详情使用隔离的图片预览，支持暂停和查看源码。请人工判断结构与运动质量。 |
| 庞贝 | 默认提供公版庞贝花园壁画切成的九块碎片，按无向邻接边计算 F1，详情列出命中、漏报和多报。可切换 RP040 v3，两个版本请分开比较。 |

RP040 原图受 [RePAIR 数据许可](https://zenodo.org/records/15800029) 约束，包内不附带。已有合法使用授权且允许发送给所选上游时，可在庞贝题中导入匹配的 `question.png`。插件验证文件大小和 SHA-256，只在进程内存中保留，重启后需重新导入。[评测数据](https://codexradar.com/data/pompeii-rp040-comparison.json) 中的争议边 CD、DF、EI 不计入 RP040 得分。

## 构建和数据

发布稳定版时，同步更新 `plugin.json`、`backend/Cargo.toml`、前端和测试包的版本及锁文件，提交后推送对应的 `vX.Y.Z` 标签。普通分支构建、PR 和手动运行仅做构建与验收。标签构建通过后自动发布六个独立安装包及 `checksums.txt`，再用两个全新的 Linux x64 宿主分别从 URL 和 GitHub 安装并运行集成测试。

[GitHub Actions](.github/workflows/build.yml) 负责构建管理页和六种原生二进制，运行测试并生成安装包。宿主仓库固定在 [v3.67.0](https://github.com/zyycn/codex-proxy-rs/tree/v3.67.0)。使用[官方打包工具](https://github.com/zyycn/codex-proxy-rs/blob/v3.67.0/backend/apps/plugin-cli/README.md)，构建时用[小补丁](scripts/plugin-cli-platforms.patch) 补齐 Intel Mac 和 Windows 两个架构的目标映射。校验步骤逐个检查 ELF、Mach-O 或 PE 文件头、协议版本、入口、清单和文件摘要。

打包后，同一次工作流会启动临时 PostgreSQL、Redis 和校验过 SHA-256 的官方 Linux x64 宿主。测试使用六个虚拟账号与回环地址上的模拟 Responses 服务，对安装、账号固定、队列操作和 Chrome 中的真实管理页进行验收。可在同一次运行的 **ui-screenshots** 中查看不同主题和屏幕尺寸的截图。测试数据只用于验证功能，不能用于比较模型能力。

后端通过[官方 SDK](https://github.com/zyycn/codex-proxy-rs/tree/v3.67.0/backend/crates/gateway-plugin/sdk) 调用宿主模型和状态接口。账号与密钥均以宿主 ID 选择，插件不读取明文凭据。队列与报告包含账号名称、模型输出和请求标识，保存在宿主的插件状态中。只有受信任的管理员应能访问测评页。无需向第三方指纹服务上传数据。

依赖和素材来源见 [NOTICE](NOTICE)。插件主体采用 [Apache-2.0](LICENSE)，ModelTrace 代码与参考库采用 [MIT](assets/ModelTrace-LICENSE)。
