import { mount, signal, Text, View } from "nsh";
import { Mdns, type MdnsService } from "nsh-mdns";

const TYPES = ["_http._tcp", "_eta._tcp", "_airplay._tcp"];

/** Scans the local network for one service type and lists what answered. */
export function Playground() {
  const type = signal(TYPES[0]!);
  const scanning = signal(false);
  const found = signal<MdnsService[]>([]);
  const problem = signal("");

  async function scan() {
    if (scanning()) return;
    scanning.set(true);
    problem.set("");
    try {
      found.set(await Mdns.browse(type(), { timeoutMs: 3000 }));
    } catch (error) {
      const { code, message } = error as { code?: string; message: string };
      problem.set(`${code ?? "ERROR"}: ${message}`);
      found.set([]);
    } finally {
      scanning.set(false);
    }
  }

  return (
    <View style={{ flex: 1, gap: 12, padding: 16 }}>
      <View style={{ flexDirection: "row", gap: 8 }}>
        <Each of={TYPES} key={(each) => each}>
          {(each) => (
            <View
              role="button"
              accessibilityLabel={each()}
              accessibilityState={{ selected: type() === each() }}
              onPress={() => type.set(each())}
              style={{ padding: 6, borderWidth: 1, borderColor: type() === each() ? "#111" : "#ccc" }}
            >
              <Text>{each()}</Text>
            </View>
          )}
        </Each>
      </View>
      <View role="button" accessibilityLabel="Scan" onPress={() => void scan()} style={{ padding: 8, backgroundColor: "#111" }}>
        <Text style={{ color: "#fff" }}>{scanning() ? "Scanning…" : "Scan"}</Text>
      </View>
      <If when={problem()}>
        <Text>{problem()}</Text>
      </If>
      <Each of={found()} key={(service) => `${service.name}@${service.host}`}>
        {(service) => (
          <View style={{ gap: 2 }}>
            <Text>{service().name}</Text>
            <Text style={{ color: "#666" }}>
              {`${service().host}:${service().port} · ${service().addresses.join(", ")}`}
            </Text>
          </View>
        )}
      </Each>
      <If when={!scanning() && !found().length && !problem()}>
        <Text style={{ color: "#666" }}>Nothing found yet.</Text>
      </If>
    </View>
  );
}

mount(() => <Playground />);
