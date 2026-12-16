import { realpathSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { orders } from "./data.js";
import { formatMoney } from "./money.js";

export function orderTotal(order) {
  return order.items.reduce((sum, item) => sum + item.cents * item.qty, 0);
}

export function orderLine(order) {
  return `${order.id}  ${order.customer.padEnd(6)}  ${formatMoney(orderTotal(order))}`;
}

export function refundLine(order) {
  if (!order.refund) return null;
  return `        refund  ${formatMoney(-order.refund)}`;
}

export function report(list) {
  const lines = [];
  let grand = 0;
  for (const order of list) {
    lines.push(orderLine(order));
    const refund = refundLine(order);
    if (refund) lines.push(refund);
    grand += orderTotal(order) - (order.refund || 0);
  }
  lines.push(`Total  ${formatMoney(grand)}`);
  return lines.join("\n");
}

if (process.argv[1] && fileURLToPath(import.meta.url) === realpathSync(process.argv[1])) {
  console.log(report(orders));
}
