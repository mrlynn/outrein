/** True for a plausible email address. Not RFC 5322, just the everyday shape. */
export function isValidEmail(s) {
  return /.+@.+/.test(s);
}
