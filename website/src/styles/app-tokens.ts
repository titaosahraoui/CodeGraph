// The app's colours, read from its stylesheet while the site is built, so the two can't drift apart.

import appCss from "../../../src/App.css?raw";

function customProperties(selector: string): string {
  const start = appCss.indexOf(`${selector} {`);
  const properties = appCss.slice(start, appCss.indexOf("}", start)).match(/--[\w-]+:[^;]+;/g);
  if (start === -1 || !properties) throw new Error(`src/App.css has no colours under ${selector}`);
  return properties.join("");
}

export const appTokens = `:root{color-scheme:dark;${customProperties(":root")}}
@media (prefers-color-scheme: light){:root{color-scheme:light;${customProperties(':root[data-theme="light"]')}}}`;
