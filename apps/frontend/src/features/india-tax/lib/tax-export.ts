import type { ExportCell } from "@/pages/allocation-targets/components/allocation-worksheet-export";
import type { GainBucket, IndianTaxCategory, IndianTaxReport, IndianTaxWarning } from "../types";
import { financialYearLabel } from "./preferences";

/**
 * Everything the export writes in words, already translated by the caller.
 * `text` takes a key under `insights:india_tax` and returns its text.
 */
export interface TaxExportLabels {
  text: (key: string, values?: Record<string, string | number>) => string;
  bucket: (bucket: GainBucket) => string;
  category: (category: IndianTaxCategory) => string;
  warning: (warning: IndianTaxWarning) => string;
}

/** What the page showed when it was exported. */
export interface TaxExportContext {
  /** ISO date of the export. */
  exportedOn: string;
  /** The account filter as the page showed it, such as "All accounts". */
  accountFilter: string;
  /** The category filter as the page showed it, such as "All categories". */
  categoryFilter: string;
}

const money = (value: number | null | undefined): ExportCell =>
  value === null || value === undefined ? "" : { decimal: value, digits: 2 };
const rate = (value: number): ExportCell => ({ decimal: value, digits: 4 });
const percent = (value: number) => `${Math.round(value * 1000) / 10}%`;

/**
 * The whole Tax page as one table for a spreadsheet: the inputs, the summary,
 * the things to check, the gains by category, advance tax, each account, each
 * sale with its exchange rates, each dividend and interest payment, and each
 * asset's category. Amounts are in rupees unless a column says otherwise.
 */
export function taxExportRows(
  report: IndianTaxReport,
  context: TaxExportContext,
  labels: TaxExportLabels,
): ExportCell[][] {
  const { text } = labels;
  const inr = (label: string) => `${label} (INR)`;
  const rows: ExportCell[][] = [];
  const blank = () => rows.push([]);
  const heading = (label: string) => rows.push([label]);

  heading(text("export_title"));
  rows.push([text("financial_year"), financialYearLabel(report.financialYear)]);
  rows.push([text("export_period"), `${report.startDate} – ${report.asOfDate}`]);
  rows.push([text("exported_on"), context.exportedOn]);
  rows.push([text("filter_account"), context.accountFilter]);
  rows.push([text("filter_category"), context.categoryFilter]);
  rows.push([text("slab_rate"), percent(report.slabRate)]);
  rows.push([
    text("surcharge"),
    report.surchargeRate === 0 ? text("surcharge_none") : percent(report.surchargeRate),
  ]);
  rows.push([text("disclaimer_title"), text("disclaimer_body")]);

  blank();
  heading(
    text("summary_title", {
      year: financialYearLabel(report.financialYear),
      date: report.asOfDate,
    }),
  );
  const totals = report.totals;
  const summary: [string, number][] = [
    [text("short_term_gain"), totals.shortTermGain],
    [text("long_term_gain"), totals.longTermGain],
    [text("dividend_income"), totals.dividendIncome],
    [text("interest_income"), totals.interestIncome],
    [text("tax_on_gains"), totals.taxOnGains],
    [text("tax_on_income"), totals.taxOnIncome],
    [text("surcharge"), totals.surcharge],
    [text("cess", { rate: percent(report.cessRate) }), totals.cess],
    [text("total_tax"), totals.totalTax],
    [text("foreign_tax_credit"), -totals.foreignTaxCredit],
    [text("tax_deducted_in_india"), -totals.taxDeductedInIndia],
    [text("net_tax"), totals.netTax],
    [text("export_st_loss_carried"), totals.shortTermLossCarriedForward],
    [text("export_lt_loss_carried"), totals.longTermLossCarriedForward],
  ];
  for (const [label, value] of summary) rows.push([inr(label), money(value)]);
  if (report.filtered && report.unfilteredNetTax != null) {
    rows.push([text("filtered_note"), money(report.unfilteredNetTax)]);
  }

  if (report.warnings.length > 0) {
    blank();
    heading(text("warnings_title"));
    for (const warning of report.warnings) rows.push([labels.warning(warning)]);
  }

  blank();
  heading(text("buckets_title"));
  rows.push([
    text("col_category"),
    text("col_section"),
    text("col_rate"),
    inr(text("col_gains")),
    inr(text("col_losses")),
    inr(text("col_set_off")),
    inr(text("col_exemption")),
    inr(text("col_taxable")),
    inr(text("col_tax")),
  ]);
  for (const bucket of report.buckets) {
    rows.push([
      labels.bucket(bucket.bucket),
      bucket.section ?? text("slab_section"),
      percent(bucket.rate),
      money(bucket.gains),
      money(bucket.losses),
      money(bucket.lossesSetOff),
      money(bucket.exemption),
      money(bucket.taxable),
      money(bucket.tax),
    ]);
  }

  blank();
  heading(text("instalments_title"));
  rows.push([text("instalments_hint")]);
  rows.push([
    text("col_due_date"),
    inr(text("col_cumulative")),
    text("col_share"),
    inr(text("col_due_by_date")),
    inr(text("col_amount_instalment")),
  ]);
  for (const instalment of report.instalments) {
    rows.push([
      instalment.dueDate,
      money(instalment.cumulativeTax),
      percent(instalment.share),
      money(instalment.dueByDate),
      money(instalment.amount),
    ]);
  }

  blank();
  heading(text("accounts_title"));
  rows.push([
    text("col_account"),
    text("col_currency"),
    inr(text("short_term_gain")),
    inr(text("long_term_gain")),
    inr(text("col_income")),
    text("col_sales"),
  ]);
  for (const account of report.accounts) {
    rows.push([
      account.accountName,
      account.currency,
      money(account.shortTermGain),
      money(account.longTermGain),
      money(account.income),
      account.saleCount,
    ]);
  }

  blank();
  heading(text("sales_title"));
  rows.push([
    text("col_sale_date"),
    text("col_asset"),
    text("col_asset_name"),
    text("col_account"),
    text("col_acquired"),
    text("col_asset_category"),
    text("col_taxed_as"),
    text("col_quantity"),
    text("col_currency"),
    text("col_proceeds_foreign"),
    text("col_fx_rate_sale"),
    text("col_cost_foreign"),
    text("col_fx_rate_cost"),
    inr(text("col_proceeds")),
    inr(text("col_cost")),
    inr(text("col_gain")),
    text("grandfathered"),
  ]);
  for (const sale of report.sales) {
    rows.push([
      sale.saleDate,
      sale.symbol,
      sale.name,
      sale.accountName,
      sale.acquiredDate,
      labels.category(sale.category),
      labels.bucket(sale.bucket),
      sale.quantity,
      sale.currency,
      money(sale.proceeds),
      rate(sale.proceedsFxRate),
      money(sale.cost),
      rate(sale.costFxRate),
      money(sale.proceedsInr),
      money(sale.costInr),
      money(sale.gainInr),
      sale.grandfathered ? text("export_yes") : "",
    ]);
  }

  blank();
  heading(text("income_title"));
  rows.push([
    text("col_date"),
    text("col_asset"),
    text("col_account"),
    text("col_type"),
    text("col_currency"),
    text("col_amount_foreign"),
    text("col_fx_rate"),
    inr(text("col_amount")),
    inr(text("col_withheld")),
    inr(text("col_indian_tax")),
    inr(text("col_credit")),
  ]);
  for (const item of report.income) {
    rows.push([
      item.date,
      item.symbol,
      item.accountName,
      item.incomeType === "DIVIDEND" ? text("dividend_income") : text("interest_income"),
      item.currency,
      money(item.amount),
      rate(item.fxRate),
      money(item.amountInr),
      money(item.taxWithheldInr),
      money(item.indianTax),
      money(item.foreignTaxCredit),
    ]);
  }

  blank();
  heading(text("categories_title"));
  rows.push([
    text("col_asset"),
    text("col_asset_name"),
    text("col_asset_category"),
    text("col_source"),
  ]);
  for (const asset of report.assets) {
    rows.push([
      asset.symbol,
      asset.name,
      labels.category(asset.category),
      asset.source === "user" ? text("source_user") : text("guessed"),
    ]);
  }

  return rows;
}

/** india-tax_FY2026-27_2026-12-22.csv */
export function taxExportFileName(financialYear: number, exportedOn: string): string {
  const year = financialYearLabel(financialYear).replace(/\s+/g, "");
  return `india-tax_${year}_${exportedOn}.csv`;
}
