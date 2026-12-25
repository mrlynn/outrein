import { expect, it } from "vitest";
import { priceLine, shortPrice, testCost } from "./cloudPrice";

const flash = { price: { prompt: 0.075, completion: 0.4 } };

it("says what a model costs, and nothing for one that is free to run", () => {
  expect(priceLine(flash)).toBe("$0.075 to read and $0.40 to write a million tokens");
  expect(shortPrice(flash)).toBe("$0.075 in, $0.40 out");
  expect(shortPrice({ price: { prompt: 0, completion: 0 } })).toBe("free");
  expect(priceLine({ price: null })).toBeNull();
  expect(priceLine({})).toBeNull();
});

it("guesses what a test costs", () => {
  expect(testCost(flash, "engineering", 12, 1)).toBe("about 5 cents");
  expect(testCost(flash, "science", 12, 1)).toBe("less than a cent");
  expect(testCost({ price: { prompt: 5, completion: 25 } }, "engineering", 12, 3)).toBe("about $9.54");
  expect(testCost({}, "engineering", 12, 1)).toBeNull();
  expect(testCost(flash, "someone's own", 12, 1)).toBeNull();
});
