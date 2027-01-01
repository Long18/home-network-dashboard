/** The text phones read from a Wi-Fi code. Some characters have a meaning there, so they are escaped. */
export function wifiCode(ssid: string, password: string) {
  const safe = (text: string) => text.replace(/[\\;,":]/g, "\\$&");
  return password ? `WIFI:T:WPA;S:${safe(ssid)};P:${safe(password)};;` : `WIFI:T:nopass;S:${safe(ssid)};;`;
}
