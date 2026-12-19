# nsh-mdns cookbook

Recipes for [nsh-mdns](../README.md). Each one is a complete `App.tsx` for an nsh app that lists `nsh-mdns` in its `nsh.json` dependencies. On iOS and macOS, every service type a recipe browses must also be listed in `NSBonjourServices` (see the [README](../README.md#install)).

- [Scan on a button press](#scan-on-a-button-press)
- [Handle each error](#handle-each-error)
- [Match an instance by its TXT record](#match-an-instance-by-its-txt-record)
- [Rescan while a screen is shown](#rescan-while-a-screen-is-shown)
- [Load the module only where it exists](#load-the-module-only-where-it-exists)

<a id="scan-on-a-button-press"></a>
## Scan on a button press

Use this to let the user start one scan and see what answered.

```tsx
import { mount, signal, Text, View } from "nsh";
import { Mdns, type MdnsService } from "nsh-mdns";

function Nearby() {
  const scanning = signal(false);
  const scanned = signal(false);
  const found = signal<MdnsService[]>([]);
  const problem = signal("");

  async function scan() {
    if (scanning()) return;
    scanning.set(true);
    problem.set("");
    try {
      found.set(await Mdns.browse("_http._tcp", { timeoutMs: 3000 }));
    } catch (error) {
      problem.set((error as Error).message);
      found.set([]);
    } finally {
      scanning.set(false);
      scanned.set(true);
    }
  }

  return (
    <View style={{ flex: 1, gap: 12, padding: 16 }}>
      <View role="button" accessibilityLabel="Scan" onPress={() => void scan()}>
        <Text>{scanning() ? "Scanning…" : "Scan"}</Text>
      </View>
      <If when={problem()}>
        <Text>{problem()}</Text>
      </If>
      <Each of={found()} key={(service) => `${service.name}@${service.host}`}>
        {(service) => (
          <View style={{ gap: 2 }}>
            <Text>{service().name}</Text>
            <Text>{`${service().host}:${service().port} · ${service().addresses.join(", ")}`}</Text>
          </View>
        )}
      </Each>
      <If when={scanned() && !scanning() && !problem() && found().length === 0}>
        <Text>Nothing found</Text>
      </If>
    </View>
  );
}

mount(() => <Nearby />);
```

<a id="handle-each-error"></a>
## Handle each error

Use this to tell the user what to do for each way a scan can fail, and to hide discovery where the platform has none.

```tsx
import { mount, signal, Text, View } from "nsh";
import { Mdns, type MdnsService } from "nsh-mdns";

type BrowseError = Error & { code?: string; serviceType?: string };

function Nearby() {
  const found = signal<MdnsService[]>([]);
  const problem = signal("");
  const unavailable = signal(false);

  async function scan() {
    problem.set("");
    try {
      found.set(await Mdns.browse("_http._tcp"));
    } catch (error) {
      const { code, message, serviceType } = error as BrowseError;
      switch (code) {
        case "ERR_ACCESS_DENIED":
          problem.set("Allow Local Network for this app in Settings › Privacy & Security › Local Network, then scan again.");
          break;
        case "ERR_FEATURE_UNAVAILABLE_ON_PLATFORM":
          unavailable.set(true);
          break;
        case "ERR_NSH_MDNS_INVALID_TYPE":
          problem.set(`Not a service type: ${serviceType}`);
          break;
        default:
          problem.set(`Discovery failed: ${message}`);
      }
    }
  }

  return (
    <If when={!unavailable()}>
      <View style={{ gap: 12, padding: 16 }}>
        <View role="button" accessibilityLabel="Scan" onPress={() => void scan()}>
          <Text>Scan</Text>
        </View>
        <If when={problem()}>
          <Text>{problem()}</Text>
        </If>
        <Each of={found()} key={(service) => `${service.name}@${service.host}`}>
          {(service) => <Text>{service().name}</Text>}
        </Each>
      </View>
    </If>
  );
}

mount(() => <Nearby />);
```

<a id="match-an-instance-by-its-txt-record"></a>
## Match an instance by its TXT record

Use this when the service advertises an ID in its TXT record (here `hostId`) and the app needs the address of one known instance. IPv6 addresses go in brackets in a URL.

```tsx
import { mount, signal, Text, View } from "nsh";
import { Mdns, type MdnsService } from "nsh-mdns";

/** An address as it goes in a URL: IPv6 in brackets. */
function urlHost(address: string): string {
  return address.includes(":") ? `[${address}]` : address;
}

/** The service's URL from its first address, or undefined when it has none. */
function urlOf(service: MdnsService): string | undefined {
  const address = service.addresses[0];
  return address === undefined ? undefined : `http://${urlHost(address)}:${service.port}`;
}

/** The URL of the `_eta._tcp` instance whose TXT `hostId` is `hostId`. */
async function findHost(hostId: string): Promise<string | undefined> {
  const services = await Mdns.browse("_eta._tcp");
  const service = services.find((each) => each.txt.hostId === hostId);
  return service && urlOf(service);
}

function Connect() {
  const url = signal("");
  const problem = signal("");

  async function find() {
    problem.set("");
    try {
      const found = await findHost("h1");
      if (found) url.set(found);
      else problem.set("That host is not on this network.");
    } catch (error) {
      problem.set((error as Error).message);
    }
  }

  return (
    <View style={{ gap: 12, padding: 16 }}>
      <View role="button" accessibilityLabel="Find host" onPress={() => void find()}>
        <Text>Find host</Text>
      </View>
      <If when={url()}>
        <Text>{url()}</Text>
      </If>
      <If when={problem()}>
        <Text>{problem()}</Text>
      </If>
    </View>
  );
}

mount(() => <Connect />);
```

<a id="rescan-while-a-screen-is-shown"></a>
## Rescan while a screen is shown

Use this to keep a list current while a screen is open: it scans at once, then every 10 seconds, skips a tick while a scan still runs, and stops when the screen goes away.

```tsx
import { cleanup, mount, signal, Text, View } from "nsh";
import { Mdns, type MdnsService } from "nsh-mdns";

function Nearby() {
  const found = signal<MdnsService[]>([]);
  const problem = signal("");
  let running = false;

  async function scan() {
    if (running) return;
    running = true;
    try {
      found.set(await Mdns.browse("_http._tcp", { timeoutMs: 3000 }));
      problem.set("");
    } catch (error) {
      problem.set((error as Error).message);
    } finally {
      running = false;
    }
  }

  void scan();
  const timer = setInterval(() => void scan(), 10_000);
  cleanup(() => clearInterval(timer));

  return (
    <View style={{ gap: 12, padding: 16 }}>
      <If when={problem()}>
        <Text>{problem()}</Text>
      </If>
      <Each of={found()} key={(service) => `${service.name}@${service.host}`}>
        {(service) => <Text>{`${service().name} · ${service().host}:${service().port}`}</Text>}
      </Each>
    </View>
  );
}

mount(() => <Nearby />);
```

<a id="load-the-module-only-where-it-exists"></a>
## Load the module only where it exists

Use this when the app also builds for the web, where the module is not linked. List the dependency only for native targets in `nsh.json`:

```json
{
  "dependencies": {
    "nsh-mdns": {
      "github": "Fldicoahkiin/nsh-mdns",
      "tag": "v0.1.1",
      "version": "^0.1.1",
      "targets": ["ios", "android", "macos", "windows", "linux"]
    }
  }
}
```

Then load it with `import()` behind a platform check. A type-only import is removed at build time, so it is safe on every target.

```tsx
import { mount, platform, signal, Text, View } from "nsh";
import type { MdnsService } from "nsh-mdns";

/** Services of `serviceType`; none on the web, where the module is not linked. */
async function browse(serviceType: string): Promise<MdnsService[]> {
  if (platform.os === "web") return [];
  const { Mdns } = await import("nsh-mdns");
  return Mdns.browse(serviceType);
}

function Nearby() {
  const found = signal<MdnsService[]>([]);
  const problem = signal("");

  async function scan() {
    problem.set("");
    try {
      found.set(await browse("_http._tcp"));
    } catch (error) {
      problem.set((error as Error).message);
    }
  }

  return (
    <If when={platform.os !== "web"}>
      <View style={{ gap: 12, padding: 16 }}>
        <View role="button" accessibilityLabel="Scan" onPress={() => void scan()}>
          <Text>Scan</Text>
        </View>
        <If when={problem()}>
          <Text>{problem()}</Text>
        </If>
        <Each of={found()} key={(service) => `${service.name}@${service.host}`}>
          {(service) => <Text>{service().name}</Text>}
        </Each>
      </View>
    </If>
  );
}

mount(() => <Nearby />);
```
