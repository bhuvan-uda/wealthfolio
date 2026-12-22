import { describe, expect, it } from "vitest";
import { toCsv } from "@/pages/allocation-targets/components/allocation-worksheet-export";
import type { IndianTaxReport } from "../types";
import { taxExportFileName, taxExportRows, type TaxExportLabels } from "./tax-export";

const labels: TaxExportLabels = {
  text: (key, values) => (values ? `${key}${JSON.stringify(values)}` : key),
  bucket: (bucket) => `bucket:${bucket}`,
  category: (category) => `category:${category}`,
  warning: (warning) => `warning:${warning.code}`,
};

const report: IndianTaxReport = {
  financialYear: 2026,
  startDate: "2026-04-01",
  endDate: "2027-03-31",
  asOfDate: "2026-12-22",
  currency: "INR",
  slabRate: 0.3,
  surchargeRate: 0,
  cessRate: 0.04,
  totals: {
    shortTermGain: 34834.04,
    longTermGain: 0,
    dividendIncome: 2487.51,
    interestIncome: 0,
    taxOnGains: 10450.21,
    taxOnIncome: 746.25,
    surcharge: 0,
    cess: 447.86,
    totalTax: 11644.32,
    foreignTaxCredit: 621.88,
    taxDeductedInIndia: 0,
    netTax: 11022.44,
    shortTermLossCarriedForward: 0,
    longTermLossCarriedForward: 0,
  },
  buckets: [
    {
      bucket: "shortTermSlab",
      section: null,
      rate: 0.3,
      gains: 34834.04,
      losses: 0,
      lossesSetOff: 0,
      exemption: 0,
      taxable: 34834.04,
      tax: 10450.21,
    },
  ],
  accounts: [
    {
      accountId: "a1",
      accountName: "Vested",
      currency: "USD",
      shortTermGain: 34834.04,
      longTermGain: 0,
      income: 2487.51,
      saleCount: 1,
    },
  ],
  sales: [
    {
      accountId: "a1",
      accountName: "Vested",
      assetId: "GDXJ",
      symbol: "GDXJ",
      name: "=HYPERLINK(evil)",
      category: "other",
      saleDate: "2026-05-06",
      acquiredDate: "2025-09-22",
      quantity: 11,
      term: "shortTerm",
      bucket: "shortTermSlab",
      currency: "USD",
      proceeds: 1331.18,
      cost: 1039.89,
      proceedsFxRate: 94.88,
      costFxRate: 87.96,
      proceedsInr: 126302.77,
      costInr: 91468.72,
      gainInr: 34834.04,
      grandfathered: false,
    },
  ],
  income: [
    {
      accountId: "a1",
      accountName: "Vested",
      assetId: "ACN",
      symbol: "ACN",
      incomeType: "DIVIDEND",
      date: "2026-08-14",
      currency: "USD",
      amount: 26.08,
      fxRate: 95.38,
      amountInr: 2487.51,
      taxWithheld: 6.52,
      taxWithheldInr: 621.88,
      foreignWithholding: true,
      indianTax: 776.1,
      foreignTaxCredit: 621.88,
    },
  ],
  assets: [
    { assetId: "GDXJ", symbol: "GDXJ", name: "VanEck", category: "other", source: "guessed" },
  ],
  instalments: [
    {
      dueDate: "2026-06-15",
      share: 0.15,
      cumulativeTax: 11022.44,
      dueByDate: 1653.37,
      amount: 1653.37,
    },
  ],
  warnings: [{ code: "marketExchangeRates" }],
  filtered: true,
  unfilteredNetTax: 172979.3,
};

const context = {
  exportedOn: "2026-12-22",
  accountFilter: "Vested",
  categoryFilter: "All categories",
};

describe("taxExportRows", () => {
  const rows = taxExportRows(report, context, labels);
  const csv = toCsv(rows);

  it("starts with the inputs the page was showing", () => {
    expect(rows[0]).toEqual(["export_title"]);
    expect(rows).toContainEqual(["financial_year", "FY 2026-27"]);
    expect(rows).toContainEqual(["filter_account", "Vested"]);
    expect(rows).toContainEqual(["slab_rate", "30%"]);
    expect(rows).toContainEqual(["surcharge", "surcharge_none"]);
  });

  it("writes each sale with both exchange rates and the rupee amounts", () => {
    expect(csv).toContain(
      '"2026-05-06","GDXJ","\'=HYPERLINK(evil)","Vested","2025-09-22","category:other","bucket:shortTermSlab","11","USD","1331.18","94.8800","1039.89","87.9600","126302.77","91468.72","34834.04",""',
    );
  });

  it("writes dividends, warnings, the filter note and every section", () => {
    expect(csv).toContain('"2026-08-14","ACN","Vested","dividend_income","USD","26.08","95.3800"');
    expect(csv).toContain('"warning:marketExchangeRates"');
    expect(csv).toContain('"filtered_note","172979.30"');
    for (const section of [
      "buckets_title",
      "instalments_title",
      "accounts_title",
      "sales_title",
      "income_title",
      "categories_title",
    ]) {
      expect(rows).toContainEqual([section]);
    }
  });

  it("shows the credits as deductions in the summary", () => {
    expect(rows).toContainEqual(["foreign_tax_credit (INR)", { decimal: -621.88, digits: 2 }]);
  });
});

describe("taxExportFileName", () => {
  it("names the file by year and date", () => {
    expect(taxExportFileName(2026, "2026-12-22")).toBe("india-tax_FY2026-27_2026-12-22.csv");
  });
});
