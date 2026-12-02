// Dollars as typed in a form, cents as stored. The conversion works on the
// digits themselves, so no amount ever passes through a fraction.

/** "129.50" becomes 12950. Returns null if the text is not a dollar amount. */
export function dollarsToCents(text: string): number | null {
  const match = /^(-?)(\d*)(?:\.(\d{0,2}))?$/.exec(text.trim().replace(/[$,]/g, ""));
  if (!match || (match[2] === "" && !match[3])) return null;
  const cents = Number(match[2] || "0") * 100 + Number((match[3] ?? "").padEnd(2, "0"));
  return match[1] && cents !== 0 ? -cents : cents;
}

/** 12950 becomes "$129.50", -500 becomes "-$5.00". */
export function formatMoney(cents: number): string {
  return `${cents < 0 ? "-" : ""}$${centsToDollars(Math.abs(cents))}`;
}

/** 12950 becomes "129.50". */
export function centsToDollars(cents: number): string {
  const abs = Math.abs(cents);
  return `${cents < 0 ? "-" : ""}${Math.trunc(abs / 100)}.${String(abs % 100).padStart(2, "0")}`;
}
