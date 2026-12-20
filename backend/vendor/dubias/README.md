# Dubias 离线评分模块

来自 [Ikaleio/dubias 的 Rust SDK](https://github.com/Ikaleio/dubias/tree/9db0f219503bbad738f98d26624992486e47108a/sdk/rust)，版本 0.4.0，按 [MIT 许可](../../../assets/Dubias-LICENSE) 分发。

- 保留题面模板、整数解析、序列检查、特征提取、排名、重排及校准逻辑。使用 SDK 的宽松模式，允许不足三轮时给出初步排名。
- 本地修改集中在 `lib.rs`、`data.rs` 和 `challenge.rs`。提供从字节切片加载的入口，移除下载、缓存、网络请求及未使用的挑战 UUID。请求由宿主统一执行。
- 更新时从同一上游提交取出 `data/shared_detector.bin` 放入项目根目录的 `assets/`。当前文件 SHA-256 为 `fcb574e118f6ed1a5d60594284125d9fa9c69ff1dc286b7b94fd7bf162646fd2`。从 `data/unified_bank.json` 提取 `built_at` 和原序的 `models`，每个模型仅保留 `id`、`display_name`、`family`、`family_name`、`response_count`，保存为 `assets/models.json`。解码时核对版本、模型顺序、样本数与校准绑定。
- `tests/dubias-sample.json` 取自同一提交 `data/unified_reference.jsonl` 中首条 gpt-5.4 记录的前三段回答。更新时用官方 TypeScript SDK 加载同一份数据，以每轮 `expected_count = 300` 复核候选顺序、分数和概率，再运行 `cargo test --locked --manifest-path backend/Cargo.toml`。这些样本用于验证实现一致性，不用于估算识别准确率。
