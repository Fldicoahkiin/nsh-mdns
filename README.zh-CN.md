[English](README.md) · 简体中文

# nsh-mdns

在 [Native Shell](https://nsh.dev) 应用中用 TSX 发现局域网内的服务（mDNS / DNS-SD，Bonjour）。

一次调用即可监听某个服务类型（如 `_http._tcp`），解析每个响应的实例，返回它的主机名、端口、地址和 TXT 记录。在 macOS 和 iOS 上使用系统自带的 DNS-SD（`dns_sd.h`）；在 Windows、Linux 和 Android 上使用 [`mdns-sd`](https://crates.io/crates/mdns-sd) crate。

```tsx
import { mount, signal, Text, View } from "nsh";
import { Mdns, type MdnsService } from "nsh-mdns";

function Nearby() {
  const found = signal<MdnsService[]>([]);
  const scan = async () => found.set(await Mdns.browse("_http._tcp"));

  return (
    <View style={{ gap: 8, padding: 16 }}>
      <View role="button" accessibilityLabel="Scan" onPress={() => void scan()}>
        <Text>Scan</Text>
      </View>
      <Each of={found()} key={(service) => `${service.name}@${service.host}`}>
        {(service) => <Text>{`${service().name} · ${service().host}:${service().port}`}</Text>}
      </Each>
    </View>
  );
}

mount(() => <Nearby />);
```

常见任务的可直接复制的示例见 [cookbook](docs/cookbook.md)（英文）。

<a id="install"></a>
## 安装

在应用的 `nsh.json` 中添加依赖：

```json
{
  "dependencies": {
    "nsh-mdns": { "github": "Fldicoahkiin/nsh-mdns", "tag": "v0.1.2", "version": "^0.1.2" }
  }
}
```

需要 nsh 0.10 或更高版本。

在 iOS 和 macOS 上，应用要在自己的 `nsh.json` 中把它浏览的每个服务类型列在 `NSBonjourServices` 里。

```json
{
  "ios": { "infoPlist": { "NSBonjourServices": ["_eta._tcp"] } },
  "macos": { "infoPlist": { "NSBonjourServices": ["_eta._tcp"] } }
}
```

## API

```ts
import { Mdns, type MdnsService, type BrowseOptions } from "nsh-mdns";

Mdns.browse(serviceType: string, options?: BrowseOptions | null): Promise<MdnsService[]>

interface BrowseOptions {
  timeoutMs?: number | null; // 默认 3000，最大 30000
}

interface MdnsService {
  name: string;                // 实例广播的名称，如 "Studio"
  host: string;                // 如 "studio.local."
  port: number;
  addresses: string[];         // IPv4 在前、IPv6 在后，不重复，不含链路本地 IPv6（fe80::）
  txt: Record<string, string>; // TXT 条目；没有值的键对应 ""
}
```

`browse` 在超时时间内监听 `serviceType` 的实例，把每个实例解析为主机名、端口、地址和 TXT，最后返回按名称排序的列表。服务类型的格式为 `_name._tcp` 或 `_name._udp`；可以带结尾的 `.local.`，不区分大小写。超过 30000 的超时按 30000 处理；一次浏览最多返回 64 个实例（`MAX_SERVICES`），网络里应答更多时只取前 64 个。

在 Apple 平台上，大约前一半的超时时间用于监听实例，其余时间用于解析。调用在引擎线程之外执行，等待期间界面保持响应。

## 错误

`browse` 失败时抛出带 `code` 的 JS 错误：

| `code` | 何时出现 | 附加字段 |
|---|---|---|
| `ERR_NSH_MDNS_INVALID_TYPE` | `serviceType` 不是服务类型（`TypeError`） | `serviceType` |
| `ERR_ACCESS_DENIED` | 用户或系统拒绝了本地网络访问（iOS、macOS） | `permission: "localNetwork"` |
| `ERR_FEATURE_UNAVAILABLE_ON_PLATFORM` | 平台没有本地网络发现功能（Web、HarmonyOS） | |
| `ERR_NSH_MDNS_FAILED` | 系统的发现过程失败 | |

[cookbook](docs/cookbook.md#handle-each-error) 中有每个错误码的处理示例。

## 平台

| 平台 | 实现方式 | 验证情况 |
|---|---|---|
| macOS | 系统 DNS-SD（`dns_sd.h`） | 已在真实网络上测试：用 `dns-sd -R` 发布的服务能被找到，端口、TXT 和地址正确 |
| iOS | 系统 DNS-SD | 可以构建；尚未在真机上运行 |
| Windows、Linux | `mdns-sd` crate，自行收发组播 | 可以构建；同一测试在 CI 中运行 |
| Android | `mdns-sd`，配合 Wi-Fi 组播锁 | 可以构建；尚未在真机上运行 |
| Web、HarmonyOS | 不可用：`ERR_FEATURE_UNAVAILABLE_ON_PLATFORM` | — |

Apple 平台使用系统 DNS-SD，是因为 iOS 应用若要自行收发组播，需要 Apple 按申请授予的 entitlement（TN3179）。而通过 Bonjour 浏览 `NSBonjourServices` 中列出的服务类型不需要这项 entitlement。

### iOS 和 macOS

本 crate 设置了默认的 `NSLocalNetworkUsageDescription`："Finds devices and services on your local network."。要使用自己的说明文字，在应用的 `ios.infoPlist` 和 `macos.infoPlist` 中设置这个键。应用第一次浏览时，系统会弹出本地网络权限提示；用户拒绝后，`browse` 抛出 `ERR_ACCESS_DENIED`。

### Android

本 crate 会添加 `INTERNET`、`ACCESS_WIFI_STATE` 和 `CHANGE_WIFI_MULTICAST_STATE` 权限，并在浏览监听期间持有 Wi-Fi 组播锁。没有这个锁，Android 会丢弃组播包。

### Web

浏览器不提供本地网络发现。同时构建 Web 版本的应用可以只为原生目标链接本模块，并用 `import()` 加载；见 [cookbook](docs/cookbook.md#load-the-module-only-where-it-exists)。

## Rust

默认 feature `nsh` 提供 TSX 模块。设置 `default-features = false` 后，本 crate 是普通的 Rust 库：

```toml
[dependencies]
nsh-mdns = { git = "https://github.com/Fldicoahkiin/nsh-mdns", tag = "v0.1.2", default-features = false }
```

```rust
use std::time::Duration;

fn main() -> Result<(), nsh_mdns::MdnsError> {
    for service in nsh_mdns::browse("_http._tcp", Duration::from_secs(3))? {
        println!("{} {}:{} {:?}", service.name, service.host, service.port, service.addresses);
    }
    Ok(())
}
```

```rust
pub fn browse(service_type: &str, timeout: Duration) -> Result<Vec<Service>, MdnsError>;

pub struct Service {
    pub name: String,
    pub host: String,
    pub port: u16,
    pub addresses: Vec<String>,
    pub txt: BTreeMap<String, String>,
}

pub enum MdnsError { InvalidType(String), Unsupported, Denied, Failed(String) }

pub const MAX_TIMEOUT: Duration; // 30 秒
pub const MAX_SERVICES: usize;   // 64
```

`browse` 会阻塞到超时结束；不要在需要保持响应的线程上调用。本 crate 需要 Rust 1.88（edition 2024）。

## 开发

- `examples/playground` 是一个 nsh 应用，扫描 `_http._tcp`、`_eta._tcp` 和 `_airplay._tcp` 并列出结果。在该目录下运行 `nsh run` 启动；运行 `nsh test` 执行它的测试。
- `cargo run --example scan -- _http._tcp 3` 列出此网络中应答的服务。
- `cargo test` 运行单元测试。
- `cargo test -- --include-ignored` 还会运行一个真实网络测试：在本机发布一个服务并找到它。
- 先运行 `python3 scripts/extract-doc-snippets.py`，再在 `examples/playground` 里运行 `nsh check`，会用本模块对这份 README 和 cookbook 里的每个 TSX 示例做类型检查。

## 许可证

MIT OR Apache-2.0，任选其一。
