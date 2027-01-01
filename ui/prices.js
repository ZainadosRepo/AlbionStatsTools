// Market prices from the Albion Online Data Project.

import { buildAlbionDataPriceUrl, summarizeMarketPrices } from "./meter.js";
import { ui } from "./store.js";

// Longer lists make addresses the service refuses.
const ITEMS_PER_CALL = 40;

export async function fetchPrices(ids, qualities = [1, 2, 3]) {
  const unique = [...new Set(ids)];
  const { region, selectedCities } = ui.settings;
  const calls = [];
  for (let i = 0; i < unique.length; i += ITEMS_PER_CALL) {
    calls.push(
      fetch(buildAlbionDataPriceUrl(region, unique.slice(i, i + ITEMS_PER_CALL), selectedCities, qualities)).then((answer) => {
        if (!answer.ok) throw new Error(`réponse ${answer.status}`);
        return answer.json();
      }),
    );
  }
  return summarizeMarketPrices((await Promise.all(calls)).flat());
}
