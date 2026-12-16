import type { IndianTaxCategory, IndianTaxPreferences } from "../types";

export const DEFAULT_SLAB_RATE = 0.3;
export const SURCHARGE_RATES = [0, 0.1, 0.15, 0.25] as const;
export const TAX_CATEGORIES: IndianTaxCategory[] = [
  "listedEquity",
  "specifiedMutualFund",
  "otherListed",
  "other",
];

export const isTaxCategory = (value: unknown): value is IndianTaxCategory =>
  typeof value === "string" && (TAX_CATEGORIES as string[]).includes(value);

const rateOr = (value: unknown, fallback: number, max: number): number =>
  typeof value === "number" && Number.isFinite(value) && value >= 0 && value <= max
    ? value
    : fallback;

/** Reads saved preferences, dropping anything that is not a valid value. */
export function readIndianTaxPreferences(raw: unknown): IndianTaxPreferences {
  const source = raw && typeof raw === "object" ? (raw as Record<string, unknown>) : {};
  const categories: Record<string, IndianTaxCategory> = {};
  const rawCategories = source.assetCategories;
  if (rawCategories && typeof rawCategories === "object") {
    for (const [assetId, category] of Object.entries(rawCategories)) {
      if (isTaxCategory(category)) categories[assetId] = category;
    }
  }
  return {
    slabRate: rateOr(source.slabRate, DEFAULT_SLAB_RATE, 0.5),
    surchargeRate: rateOr(source.surchargeRate, 0, 0.37),
    assetCategories: categories,
  };
}

/** The financial year (by its starting calendar year) that contains `date`. */
export function financialYearOf(date: Date): number {
  return date.getMonth() >= 3 ? date.getFullYear() : date.getFullYear() - 1;
}

/** "2026" becomes "FY 2026-27". */
export function financialYearLabel(year: number): string {
  return `FY ${year}-${String((year + 1) % 100).padStart(2, "0")}`;
}
