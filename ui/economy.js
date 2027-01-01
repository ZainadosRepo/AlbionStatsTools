// Economy tab: the crafting calculator beside the market.

import { html } from "./vendor/preact.js";
import { Craft } from "./craft.js";
import { Market } from "./market.js";

export const Economy = ({ snapshot }) => html`
  <div class="columns economy">
    <${Craft} />
    <div class="stack"><${Market} snapshot=${snapshot} /></div>
  </div>`;
