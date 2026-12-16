/** [region, total] pairs in the order the regions are listed. */
export function regionTotals(data) {
  return data.regions.map((region) => {
    const total = (data.sales[region.id] ?? []).reduce((sum, s) => sum + s.amount, 0);
    return [region.name, total];
  });
}
