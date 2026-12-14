import { realpathSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { orders } from "./data.js";

export function orderTotal(order) {
  return order.items.reduce((sum, item) => sum + item.cents * item.qty, 0);
}

export function orderLine(order) {
  const total = orderTotal(order);
  const sign = total < 0 ? "-" : "";
  const abs = Math.abs(total);
  const dollars = Math.floor(abs / 100).toString().replace(/\B(?=(\d{3})+(?!\d))/g, ",");
  const cents = String(abs % 100).padStart(2, "0");
  return `${order.id}  ${order.customer.padEnd(6)}  ${sign}$${dollars}.${cents}`;
}

export function refundLine(order) {
  if (!order.refund) return null;
  const amount = -order.refund;
  const sign = amount < 0 ? "-" : "";
  const abs = Math.abs(amount);
  const dollars = Math.floor(abs / 100).toString().replace(/\B(?=(\d{3})+(?!\d))/g, ",");
  const cents = String(abs % 100).padStart(2, "0");
  return `        refund  ${sign}$${dollars}.${cents}`;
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
  const sign = grand < 0 ? "-" : "";
  const abs = Math.abs(grand);
  const dollars = Math.floor(abs / 100).toString().replace(/\B(?=(\d{3})+(?!\d))/g, ",");
  const cents = String(abs % 100).padStart(2, "0");
  lines.push(`Total  ${sign}$${dollars}.${cents}`);
  return lines.join("\n");
}

if (process.argv[1] && fileURLToPath(import.meta.url) === realpathSync(process.argv[1])) {
  console.log(report(orders));
}
