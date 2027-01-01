import {
  mdiBellOutline,
  mdiCctv, mdiCellphone, mdiChartLine, mdiClose, mdiDevices, mdiEthernet, mdiGamepadVariantOutline, mdiHomeOutline,
  mdiLaptop, mdiMagnify, mdiNas, mdiPrinterOutline, mdiRouterWireless, mdiSitemapOutline, mdiTablet, mdiTelevision,
  mdiTune, mdiWeb, mdiWifi, mdiWifiStrength1, mdiWifiStrength2, mdiWifiStrength3, mdiWifiStrength4,
} from "@mdi/js";

// Ready-made icons from npm, all on the same 24 px grid. The build keeps only the ones named here.
const PATHS = {
  home: mdiHomeOutline,
  network: mdiSitemapOutline,
  devices: mdiDevices,
  traffic: mdiChartLine,
  router: mdiRouterWireless,
  settings: mdiTune,
  search: mdiMagnify,
  watched: mdiBellOutline,
  close: mdiClose,
  internet: mdiWeb,
  wifi: mdiWifi,
  wired: mdiEthernet,
  signal1: mdiWifiStrength1,
  signal2: mdiWifiStrength2,
  signal3: mdiWifiStrength3,
  signal4: mdiWifiStrength4,
  computer: mdiLaptop,
  phone: mdiCellphone,
  tv: mdiTelevision,
  tablet: mdiTablet,
  camera: mdiCctv,
  printer: mdiPrinterOutline,
  console: mdiGamepadVariantOutline,
  nas: mdiNas,
} as const;

export type IconName = keyof typeof PATHS;

export function Icon({ name, size = 20 }: { name: IconName; size?: number }) {
  return (
    <svg className="icon" width={size} height={size} viewBox="0 0 24 24" aria-hidden="true">
      <path d={PATHS[name]} fillRule="evenodd" />
    </svg>
  );
}
