// Mirrors crates/core/src/portfolio/india_tax/india_tax_model.rs.

export type IndianTaxCategory = "listedEquity" | "specifiedMutualFund" | "otherListed" | "other";
export type IndianTaxCategorySource = "user" | "guessed";
export type GainTerm = "shortTerm" | "longTerm";
export type GainBucket = "shortTermEquity" | "shortTermSlab" | "longTermEquity" | "longTermOther";

export interface IndianTaxRequest {
  /** Year the financial year starts in: 2026 means 1 Apr 2026 to 31 Mar 2027. */
  financialYear: number;
  /** Rate for income taxed at slab rates, as a fraction (0.3 = 30%). */
  slabRate: number;
  /** Surcharge rate as a fraction; capped at 15% on equity gains and dividends. */
  surchargeRate: number;
  assetCategories: Record<string, IndianTaxCategory>;
  /** Only these accounts; empty or missing means all. */
  accountIds?: string[];
  /** Only these categories; empty or missing means all. Interest with no asset is left out. */
  categories?: IndianTaxCategory[];
}

export interface IndianTaxSale {
  accountId: string;
  accountName: string;
  assetId: string;
  symbol: string;
  name: string;
  category: IndianTaxCategory;
  saleDate: string;
  acquiredDate: string;
  quantity: number;
  term: GainTerm;
  bucket: GainBucket;
  currency: string;
  proceeds: number;
  cost: number;
  proceedsFxRate: number;
  costFxRate: number;
  proceedsInr: number;
  costInr: number;
  gainInr: number;
  grandfathered: boolean;
}

export interface IndianTaxIncome {
  accountId: string;
  accountName: string;
  assetId?: string | null;
  symbol: string;
  incomeType: string;
  date: string;
  currency: string;
  amount: number;
  fxRate: number;
  amountInr: number;
  taxWithheld: number;
  taxWithheldInr: number;
  foreignWithholding: boolean;
  indianTax: number;
  foreignTaxCredit: number;
}

export interface IndianTaxBucket {
  bucket: GainBucket;
  section?: string | null;
  rate: number;
  gains: number;
  losses: number;
  lossesSetOff: number;
  exemption: number;
  taxable: number;
  tax: number;
}

export interface IndianTaxAccountSummary {
  accountId: string;
  accountName: string;
  currency: string;
  shortTermGain: number;
  longTermGain: number;
  income: number;
  saleCount: number;
}

export interface IndianTaxAssetCategory {
  assetId: string;
  symbol: string;
  name: string;
  category: IndianTaxCategory;
  source: IndianTaxCategorySource;
}

export interface IndianTaxInstalment {
  dueDate: string;
  /** Share of the tax due by this date: 0.15, 0.45, 0.75 or 1. */
  share: number;
  cumulativeTax: number;
  dueByDate: number;
  amount: number;
}

export type IndianTaxWarningCode =
  | "unmatchedSale"
  | "missingFxRate"
  | "grandfatheringPriceMissing"
  | "guessedCategories"
  | "marketExchangeRates"
  | "unmatchedTaxWithheld"
  | "treatyRateNotChecked"
  | "virtualDigitalAssetExcluded";

export interface IndianTaxWarning {
  code: IndianTaxWarningCode;
  accountName?: string;
  symbol?: string;
  date?: string;
  currency?: string;
  quantity?: number;
  count?: number;
}

export interface IndianTaxTotals {
  shortTermGain: number;
  longTermGain: number;
  dividendIncome: number;
  interestIncome: number;
  taxOnGains: number;
  taxOnIncome: number;
  surcharge: number;
  cess: number;
  totalTax: number;
  foreignTaxCredit: number;
  taxDeductedInIndia: number;
  netTax: number;
  shortTermLossCarriedForward: number;
  longTermLossCarriedForward: number;
}

export interface IndianTaxReport {
  financialYear: number;
  startDate: string;
  endDate: string;
  asOfDate: string;
  currency: string;
  slabRate: number;
  surchargeRate: number;
  cessRate: number;
  totals: IndianTaxTotals;
  buckets: IndianTaxBucket[];
  accounts: IndianTaxAccountSummary[];
  sales: IndianTaxSale[];
  income: IndianTaxIncome[];
  assets: IndianTaxAssetCategory[];
  instalments: IndianTaxInstalment[];
  warnings: IndianTaxWarning[];
  /** True when an account or category filter narrowed the report. */
  filtered: boolean;
  /** Net tax for the whole year with no filter, when `filtered` is true. */
  unfilteredNetTax: number | null;
}

/** What the Tax page keeps in settings between visits (not synced). */
export interface IndianTaxPreferences {
  slabRate: number;
  surchargeRate: number;
  assetCategories: Record<string, IndianTaxCategory>;
}
