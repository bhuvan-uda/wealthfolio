import { describe, expect, it } from "vitest";
import { financialYearLabel, financialYearOf, readIndianTaxPreferences } from "./preferences";

describe("readIndianTaxPreferences", () => {
  it("falls back to defaults for missing or invalid values", () => {
    expect(readIndianTaxPreferences(null)).toEqual({
      slabRate: 0.3,
      surchargeRate: 0,
      assetCategories: {},
    });
    expect(
      readIndianTaxPreferences({
        slabRate: 2,
        surchargeRate: "x",
        assetCategories: "y",
      }),
    ).toEqual({ slabRate: 0.3, surchargeRate: 0, assetCategories: {} });
  });

  it("keeps valid values and drops unknown categories", () => {
    expect(
      readIndianTaxPreferences({
        slabRate: 0.2,
        surchargeRate: 0.1,
        assetCategories: { a: "listedEquity", b: "bond" },
      }),
    ).toEqual({
      slabRate: 0.2,
      surchargeRate: 0.1,
      assetCategories: { a: "listedEquity" },
    });
  });
});

describe("financial years", () => {
  it("starts the year in April", () => {
    expect(financialYearOf(new Date(2027, 2, 31))).toBe(2026);
    expect(financialYearOf(new Date(2026, 3, 1))).toBe(2026);
  });

  it("labels the year with both calendar years", () => {
    expect(financialYearLabel(2026)).toBe("FY 2026-27");
    expect(financialYearLabel(2099)).toBe("FY 2099-00");
  });
});
