English · [简体中文](README.zh-CN.md)

# nsh-mdns

Find services on the local network (mDNS / DNS-SD, Bonjour) from a [Native Shell](https://nsh.dev) app in TSX.

One call listens for a service type such as `_http._tcp`, resolves each instance that answers, and returns its host, port, addresses and TXT record. On macOS and iOS it uses the system's DNS-SD (`dns_sd.h`); on Windows, Linux and Android it uses the [`mdns-sd`](https://crates.io/crates/mdns-sd) crate.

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

Copy-ready recipes for common tasks are in the [cookbook](docs/cookbook.md).

<a id="install"></a>
## Install

Add the dependency to the app's `nsh.json`:

```json
{
  "dependencies": {
    "nsh-mdns": { "github": "Fldicoahkiin/nsh-mdns", "tag": "v0.1.2", "version": "^0.1.2" }
  }
}
```

It requires nsh 0.10 or later.

On iOS and macOS, list every service type the app browses in `NSBonjourServices`, in the app's own `nsh.json`.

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
  timeoutMs?: number | null; // 3000 by default, at most 30000
}

interface MdnsService {
  name: string;                // instance name as advertised, e.g. "Studio"
  host: string;                // e.g. "studio.local."
  port: number;
  addresses: string[];         // IPv4 before IPv6, each once, link-local IPv6 (fe80::) left out
  txt: Record<string, string>; // TXT entries; a key without a value maps to ""
}
```

`browse` listens for instances of `serviceType` for the timeout, resolves each one to host, port, addresses and TXT, and resolves to the list sorted by name. The service type has the form `_name._tcp` or `_name._udp`; a trailing `.local.` is accepted, and case does not matter. A timeout above 30000 is cut to 30000, and one browse returns at most 64 instances (`MAX_SERVICES`): a network that answers with more gets the first 64.

On Apple platforms roughly the first half of the timeout listens for instances and the rest resolves them. The call runs off the engine's thread, so the UI keeps responding while it waits.

## Errors

`browse` rejects with a JS error that has a `code`:

| `code` | When | Extra fields |
|---|---|---|
| `ERR_NSH_MDNS_INVALID_TYPE` | `serviceType` is not a service type (a `TypeError`) | `serviceType` |
| `ERR_ACCESS_DENIED` | the user or the system refused local network access (iOS, macOS) | `permission: "localNetwork"` |
| `ERR_FEATURE_UNAVAILABLE_ON_PLATFORM` | the platform has no local network discovery (web, HarmonyOS) | |
| `ERR_NSH_MDNS_FAILED` | the system's discovery failed | |

The [cookbook](docs/cookbook.md#handle-each-error) shows a handler for each code.

## Platforms

| Platform | How | Verified |
|---|---|---|
| macOS | system DNS-SD (`dns_sd.h`) | tested on a real network: a service published with `dns-sd -R` is found, with port, TXT and addresses |
| iOS | system DNS-SD | builds; not yet run on a device |
| Windows, Linux | `mdns-sd` crate, sending multicast itself | builds; the same test runs in CI |
| Android | `mdns-sd` with a Wi-Fi multicast lock | builds; not yet run on a device |
| Web, HarmonyOS | not available: `ERR_FEATURE_UNAVAILABLE_ON_PLATFORM` | — |

Apple platforms use the system's DNS-SD because an iOS app may not send or receive multicast itself without an entitlement that Apple grants on request (TN3179). Bonjour for service types listed in `NSBonjourServices` needs no entitlement.

### iOS and macOS

The crate sets a default `NSLocalNetworkUsageDescription`: "Finds devices and services on your local network." To show your own text, set the key in the app's `ios.infoPlist` and `macos.infoPlist`. The system shows a local network prompt the first time the app browses; if the user declines, `browse` rejects with `ERR_ACCESS_DENIED`.

### Android

The crate adds the permissions `INTERNET`, `ACCESS_WIFI_STATE` and `CHANGE_WIFI_MULTICAST_STATE`, and holds a Wi-Fi multicast lock while a browse listens. Android drops multicast packets without that lock.

### Web

Browsers offer no local network discovery. An app that also builds for the web can link the module only for native targets and load it with `import()`; see the [cookbook](docs/cookbook.md#load-the-module-only-where-it-exists).

## Rust

The default feature `nsh` provides the TSX module. With `default-features = false` the crate is plain Rust:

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

pub const MAX_TIMEOUT: Duration; // 30 s
pub const MAX_SERVICES: usize;   // 64
```

`browse` blocks for the timeout; call it off any thread that must stay responsive. The crate needs Rust 1.88 (edition 2024).

## Development

- `examples/playground` is an nsh app that scans `_http._tcp`, `_eta._tcp` and `_airplay._tcp` and lists what it finds. Run it with `nsh run` in that folder; `nsh test` there runs its tests.
- `cargo run --example scan -- _http._tcp 3` lists what answers on this network.
- `cargo test` runs the unit tests.
- `cargo test -- --include-ignored` also runs a real-network test that publishes a service on the machine and finds it.
- `python3 scripts/extract-doc-snippets.py`, then `nsh check` in `examples/playground`, typechecks every TSX example of this README and the cookbook against the module.

## License

MIT OR Apache-2.0, at your option.
