# 管理接口 v2

v0.3.0 的管理页使用 CPR 管理桥 v2。下表的路径相对于当前插件实例的 `/api/v2/`。例如，页面通过管理桥请求 `v2/queue`，浏览器中看到的 URL 以 `/api/v2/queue` 结尾。实例、包摘要和实例修订号由宿主处理。所有接口沿用宿主管理员权限。

GET 无请求体。POST 使用 `application/json`。字段名使用 camelCase，时间为 Unix 毫秒。请求体上限 64 KiB，JSON 响应上限 1 MiB。管理路由不接受 URL 查询参数。

## 页面如何加载

| 使用位置 | 方法及路径 | 内容与边界 |
| --- | --- | --- |
| 初次进入 | GET `bootstrap` | 实例启动标识 `epoch`、资源版本 `versions`、主索引版本 `revision`、时间 `now`、偏好和上限 |
| 首页与队列 | GET `queue` | 队列版本、主索引版本、暂停状态、并行数、在队任务和巡检等待数量。冷启动恢复巡检时 `waiting` 可暂为 `null` |
| 可见页面 | POST `watch` | 等待版本变化，可附带运行中任务的轮次和输出字数 |
| 选择密钥和模型 | GET `keys`、POST `models` | 模型查询传 `clientKeyId` |
| 账号目录 | POST `accounts/query` | 传 `clientKeyId`、`model` 和可选 `cursor`，每段最多 100 个账号。用返回的 `nextCursor` 续读 |
| 更新访问权限 | POST `accounts/access` | 传 `clientKeyId`、`model`、`accountIds`，每批最多 100 个，返回权限及模型限制 |
| 首页行 | POST `accounts/summary` | 传 `question` 和 1 至 50 个不重复的 `accountIds`。每账号返回本题最近 5 条、匹配的有序 ID、巡检标记。顶层 `alarms` 为异常账号总数 |
| 手动记录 | POST `history/query` | 按 `keyword`、`question`、`status`、`accountId` 筛选。返回当前页、匹配数、全部记录数、完成数、失败数及有序 ID |
| 复制摘要或展开账号 | POST `history/summary` | 使用相同筛选，返回所有匹配摘要。复制时带上查询返回的 `version`，结果变化时返回 409 |
| 单条报告 | POST `reports/detail` | 传 `id`，返回 `job` 和 `report`。未产生正文的任务可返回 `report: null`，已淘汰记录返回 404 |
| 巡检总览 | GET `patrol/plans` | 计划卡片、去重后的统计、巡检历史条数、下一个额度重置时间。固定名单只展示范围类型 |
| 编辑计划 | POST `patrol/plan` | 传 `id`，读取完整配置，含固定名单的账号 ID |
| 巡检结果 | POST `patrol/members`、POST `patrol/history` | 分别按 `planId`、`accountId`、`alarms`、`keyword` 过滤成员和历史 |
| 题面和图片 | GET `questions`、`puzzle`、`solution`、`rp040` | 展开题目或图片时读取 |

分页查询使用 `page` 和 `pageSize`。页码从 1 开始，默认每页 10 条，最多 50 条。列表返回 `items` 和 `total`。历史的 `orderedIds` 覆盖本次筛选全部页，报告弹窗保留打开时的顺序，切换时按 ID 取正文。手动历史和巡检历史分别保留最近 100 条。

账号首屏只读取一段目录。翻页按需续读，全文搜索、全局筛选和跨页勾选可能需要读取后续目录。巡检编辑器选择范围时读取完整可用目录。提交和开始执行前分别重新校验授权。

## 变更同步

首屏并行读取 `bootstrap` 与 `queue`。页面保存 `epoch` 和六个资源版本。下例中的版本来自启动响应，后续请求使用最近一次同步结果。

```json
{
  "clientId": "desk-8f21",
  "epoch": "18fc-21",
  "versions": {
    "queue": 16,
    "history": 12,
    "plans": 15,
    "members": 15,
    "patrolHistory": 14,
    "badges": 14
  },
  "waitMs": 25000,
  "includeProgress": false
}
```

- 每个页面生成独立的 `clientId`。同一标识的下一次校验会结束上一次等待。每个实例最多同时等待 16 个客户端，超限返回 429。设 `waitMs` 为 0 可立即校验。
- 响应带有 `epoch`、`versions`、`revision` 和 `now`。仅在请求进度时附带 `progress`。版本不同或实例重启时立即返回，其余情况最多等待 25 秒。有运行中或停止中任务且打开进度面板时，等待上限为 1.2 秒。
- 队列或历史发生变化时，各视图仅重新查询正在显示的相关数据。账号摘要依赖 `history` 和 `badges`。成员页还依赖 `patrolHistory`，用于判断最近的报告是否仍在保留范围内。跨日时按计划时区刷新卡片。
- 页面隐藏时停止续订和权限复查，已发出的等待可自然结束。恢复可见时立即校验。长等待失败后采用指数退避，临时切换为短请求，空闲间隔 10 秒，查看运行进度时间隔 2 秒，约 1 分钟后重试长等待。
- `epoch` 改变时重新读取启动数据。各资源版本只用于判断缓存是否过期。主索引版本、巡检列表版本和单计划版本各有用途，不能互换。

## 写操作

| POST 路径 | 参数及并发保护 |
| --- | --- |
| `queue/submit` | `nonce`、`spec`、`accountIds`。同次提交重试复用 nonce，返回 `batch` 与 `duplicate` |
| `queue/control` | `action` 支持 `pause`、`resume`、`setConcurrency`、`cancel`、`cancelBatch`、`cancelAll`。分别按需携带 `concurrency`、`id`、`batch` 或主索引 `revision` |
| `history/clear` | 传主索引 `revision`，队列有任务或版本变化时返回 409。只清空手动记录和对应原文 |
| `reports/rescore` | 传 `id`，仅对支持重新评分的手动指纹报告生效 |
| `patrol/plans/save` | 新建传巡检总览的 `revision` 作为 `version` 并传 `config`。修改传 `id`、计划 `version` 和 `config` |
| `patrol/plans/enable` | `id`、计划 `version`、`enabled` |
| `patrol/plans/delete` | `id` 和计划 `version`。删除计划后保留已归档报告 |
| `patrol/runs/start` | `id` 和计划 `version`，可传 `accountId` 单独复测 |
| `patrol/runs/stop` | `id` 和当前 `batch`，避免停止后续批次 |

巡检写操作由路径决定，不传 `action`。收到 409 时重新读取对应版本和数据，由用户重新确认操作。失败响应的 `message` 可用于页面提示。

## 本地对照测试

在 macOS ARM64 上使用 CPR 3.70.0、v0.3.0 安装包和 6 个模拟账号。手动测试和固定名单巡检均运行 17 批糖果题，各保留最近 100 条记录。下表按同一实例的新旧接口返回对象计算紧凑 JSON 的 UTF-8 字节数，不含 HTTP 头和传输压缩。

| 场景 | 旧请求 | 新请求 | 旧响应字节 | 新响应字节 |
| --- | --- | --- | ---: | ---: |
| 空闲同步 | `api/status` | `v2/watch` | 45,490 | 166 |
| 5 个运行中、1 个排队，查看进度 | `api/status` | `v2/watch` 含进度 | 48,197 | 339 |
| 1 个巡检计划的卡片 | `api/patrol` | `v2/patrol/plans` | 52,966 | 684 |

这是每次同步或读取卡片的响应大小。打开列表、读取报告或收到资源变更时会另发请求。同一组数据的手动历史首页 10 条为 5,153 字节，巡检历史首页 10 条为 5,713 字节。实际大小受账号名称、模型和结果内容影响。

## 存储与兼容

持久化格式保持不变。Rust 执行器先写报告或成员分页，再用宿主版本检查切换主索引。只读视图在主索引写入成功或从宿主读取已提交状态后更新。冷启动可先使用主索引显示手动数据。成员按计划共享，修改时才复制。等待变更使用独立通知通道，等待期间不持有队列写锁。

常规同步直接读取实例内存。可见客户端共享主索引校验，快照超过 60 秒或出现冲突等情况时会重新核对宿主状态。报告正文按需从宿主读取。多个插件进程之间依靠主索引校验收敛。

过渡期保留原有 `/api/api/status`、`/api/api/patrol` 及其他旧管理路径。新版前端全部使用 `/api/v2/`。旧脚本可逐步迁移，升级同一实例无需迁移记录。
