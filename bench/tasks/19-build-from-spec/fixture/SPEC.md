# LRU cache

`src/lru.js` exports a class `LRUCache`.

- `new LRUCache(capacity)`: `capacity` must be a positive integer, otherwise throw a `RangeError`.
- `get(key)`: the value, or `undefined` when missing. A hit makes the key the most recently used.
- `set(key, value)`: adds or replaces. Replacing also makes the key most recently used. When adding a new key would go over capacity, first evict the least recently used key and call `onEvict(key, value)` if one was given.
- `has(key)`: true or false. Does **not** change recency.
- `delete(key)`: removes it; returns true if it was there.
- `size`: a getter with the current number of entries.
- `keys()`: an array of keys from least to most recently used.
- `new LRUCache(capacity, { onEvict })`: optional eviction callback. Not called by `delete` or replacing a value.
