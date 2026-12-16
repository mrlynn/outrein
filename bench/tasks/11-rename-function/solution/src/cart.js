import { computeTotal } from "./total.js";

export class Cart {
  constructor() {
    this.lines = [];
  }
  add(price, qty = 1) {
    this.lines.push({ price, qty });
    return this;
  }
  total() {
    return computeTotal(this.lines);
  }
}
