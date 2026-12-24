# Product notes

Facts learned from the local prototype against a Huawei HG8041X6-12 (Viettel firmware). The rewrite may support more models later. Capability is detected at runtime, not assumed from the model name.

## Goal

A local Mac and Windows app for the person who administers the home modem. Latest builds come from GitHub Releases.

## Session

- Talk to the modem over HTTPS on the LAN
- Log in with the owner's modem account
- Keep the session cookie in memory
- The firmware locks login after a small number of failed attempts (observed: 3). The app must surface remaining lock time and must not retry encodings that count as extra failures
- Bind any local helper to loopback

## Reads

- Device list: name, IP, MAC, port type, online/offline
- MAC filter state: enabled flag, allowlist vs denylist, current entries
- QoS state and existing classification rules
- WAN byte counters, sampled over time to estimate upload/download Mbps
- Per-device rate from the modem is not usable on the observed firmware. Do not show fake rates

## Writes

Every mutation needs confirmation, then a read-back of modem state.

- Block / unblock by MAC when the filter is in denylist mode
- If the filter is in allowlist mode, refuse the change. Do not flip the modem to denylist
- Kick is a temporary disconnect, not a MAC block. If the firmware has no kick operation, say so
- Protect the administering machine from kick or block. Protection list is local config, not a hardcoded address in source
- QoS: observed firmware can classify by IP and remark DSCP. It does not offer a per-MAC Mbps limit. DSCP does not guarantee higher throughput
- Devices on DHCP can change IP. A QoS rule tied to IP needs a reservation to stay attached to the same device
- Only delete QoS rules this app created in the current session, unless the owner explicitly manages a named rule

## Out of scope until proven on firmware

- Guest isolation
- Per-device bandwidth caps
- Cloud accounts, telemetry, remote admin

## UX constraints carried forward

- Destructive actions need a clear confirm
- Status is text, not color alone
- Empty, error, and unsupported-capability states are visible
