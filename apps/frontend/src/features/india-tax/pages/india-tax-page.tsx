import { openFileSaveDialog } from "@/adapters";
import { useAccounts } from "@/hooks/use-accounts";
import { csvFile, toCsv } from "@/pages/allocation-targets/components/allocation-worksheet-export";
import { useBalancePrivacy } from "@/hooks/use-balance-privacy";
import { useSettingsContext } from "@/lib/settings-provider";
import { QueryKeys } from "@/lib/query-keys";
import { useQuery } from "@tanstack/react-query";
import { AmountDisplay, useNumberFormatting } from "@wealthfolio/ui";
import { Button } from "@wealthfolio/ui/components/ui/button";
import { Alert, AlertDescription, AlertTitle } from "@wealthfolio/ui/components/ui/alert";
import { Badge } from "@wealthfolio/ui/components/ui/badge";
import { Card, CardContent, CardHeader, CardTitle } from "@wealthfolio/ui/components/ui/card";
import { Icons } from "@wealthfolio/ui/components/ui/icons";
import { Input } from "@wealthfolio/ui/components/ui/input";
import { Label } from "@wealthfolio/ui/components/ui/label";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@wealthfolio/ui/components/ui/select";
import { Skeleton } from "@wealthfolio/ui/components/ui/skeleton";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@wealthfolio/ui/components/ui/table";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { getIndianTaxReport } from "../adapters/india-tax";
import { taxExportFileName, taxExportRows } from "../lib/tax-export";
import {
  financialYearLabel,
  financialYearOf,
  isTaxCategory,
  readIndianTaxPreferences,
  SURCHARGE_RATES,
  TAX_CATEGORIES,
} from "../lib/preferences";
import type {
  GainBucket,
  IndianTaxCategory,
  IndianTaxPreferences,
  IndianTaxReport,
  IndianTaxWarning,
} from "../types";

const INR = "INR";
const FIRST_YEAR = 2018;
const ALL = "all";

const percent = (rate: number) => `${Math.round(rate * 1000) / 10}%`;

function Money({ value, currency = INR }: { value: number; currency?: string }) {
  const { isBalanceHidden } = useBalancePrivacy();
  return <AmountDisplay value={value} currency={currency} isHidden={isBalanceHidden} />;
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <Card>
      <CardHeader className="pb-2">
        <CardTitle className="text-base">{title}</CardTitle>
      </CardHeader>
      <CardContent className="overflow-x-auto">{children}</CardContent>
    </Card>
  );
}

function SummaryRow({
  label,
  value,
  strong,
  negative,
}: {
  label: string;
  value: number;
  strong?: boolean;
  negative?: boolean;
}) {
  return (
    <div
      className={`flex items-center justify-between gap-4 py-1 ${strong ? "border-t pt-2 font-semibold" : ""}`}
    >
      <span className={strong ? "" : "text-muted-foreground"}>{label}</span>
      <span className="tabular-nums">
        {negative && value !== 0 ? "− " : ""}
        <Money value={value} />
      </span>
    </div>
  );
}

export default function IndiaTaxPage() {
  const { t } = useTranslation();
  const { settings, updateSettings } = useSettingsContext();
  const saved = useMemo(
    () => readIndianTaxPreferences(settings?.indiaTaxPreferences),
    [settings?.indiaTaxPreferences],
  );
  const currentYear = financialYearOf(new Date());
  const [financialYear, setFinancialYear] = useState(currentYear);
  const [accountFilter, setAccountFilter] = useState(ALL);
  const [categoryFilter, setCategoryFilter] = useState<IndianTaxCategory | typeof ALL>(ALL);
  const { accounts } = useAccounts({ filterActive: false });
  const accountOptions = useMemo(
    () => [...accounts].sort((a, b) => a.name.localeCompare(b.name)),
    [accounts],
  );
  const [slabInput, setSlabInput] = useState(String(Math.round(saved.slabRate * 1000) / 10));

  useEffect(() => {
    setSlabInput(String(Math.round(saved.slabRate * 1000) / 10));
  }, [saved.slabRate]);

  const request = useMemo(
    () => ({
      financialYear,
      slabRate: saved.slabRate,
      surchargeRate: saved.surchargeRate,
      assetCategories: saved.assetCategories,
      accountIds: accountFilter === ALL ? [] : [accountFilter],
      categories: categoryFilter === ALL ? [] : [categoryFilter],
    }),
    [financialYear, saved, accountFilter, categoryFilter],
  );

  const { data, isLoading, error } = useQuery<IndianTaxReport, Error>({
    queryKey: [QueryKeys.INDIAN_TAX_REPORT, request],
    queryFn: () => getIndianTaxReport(request),
  });

  const save = (next: Partial<IndianTaxPreferences>) =>
    updateSettings({ indiaTaxPreferences: { ...saved, ...next } });

  const commitSlabRate = () => {
    const value = Number(slabInput);
    if (!Number.isFinite(value) || value < 0 || value > 50) {
      setSlabInput(String(Math.round(saved.slabRate * 1000) / 10));
      return;
    }
    const rate = Math.round(value * 10) / 1000;
    if (rate !== saved.slabRate) void save({ slabRate: rate });
  };

  const setCategory = (assetId: string, category: IndianTaxCategory) =>
    save({
      assetCategories: { ...saved.assetCategories, [assetId]: category },
    });

  const years = useMemo(() => {
    const list: number[] = [];
    for (let year = currentYear; year >= FIRST_YEAR; year -= 1) list.push(year);
    return list;
  }, [currentYear]);

  const bucketLabel = (bucket: GainBucket) => t(`insights:india_tax.bucket_${bucket}`);
  const categoryLabel = (category: IndianTaxCategory) =>
    t(`insights:india_tax.category_${category}`);
  // Base UI's select shows the chosen value's label only when it is given
  // the items; without them the trigger shows the raw value (an account id).
  const yearItems = years.map((year) => ({
    value: String(year),
    label: financialYearLabel(year),
  }));
  const accountItems = [
    { value: ALL, label: t("insights:india_tax.filter_all_accounts") },
    ...accountOptions.map((account) => ({ value: account.id, label: account.name })),
  ];
  const categoryItems = TAX_CATEGORIES.map((category) => ({
    value: category,
    label: categoryLabel(category),
  }));
  const categoryFilterItems = [
    { value: ALL, label: t("insights:india_tax.filter_all_categories") },
    ...categoryItems,
  ];
  const surchargeItems = SURCHARGE_RATES.map((rate) => ({
    value: String(rate),
    label: rate === 0 ? t("insights:india_tax.surcharge_none") : percent(rate),
  }));
  const warningText = (warning: IndianTaxWarning) =>
    t(`insights:india_tax.warning_${warning.code}`, {
      account: warning.accountName ?? "",
      symbol: warning.symbol ?? "",
      date: warning.date ?? "",
      currency: warning.currency ?? "",
      quantity: warning.quantity ?? "",
      number: warning.count ?? 0,
    });

  const { decimalSeparator } = useNumberFormatting();
  const exportReport = async () => {
    if (!data) return;
    try {
      const exportedOn = new Date().toLocaleDateString("en-CA");
      const rows = taxExportRows(
        data,
        {
          exportedOn,
          accountFilter:
            accountItems.find((item) => item.value === accountFilter)?.label ?? accountFilter,
          categoryFilter:
            categoryFilterItems.find((item) => item.value === categoryFilter)?.label ??
            categoryFilter,
        },
        {
          text: (key, values) => t(`insights:india_tax.${key}`, values ?? {}),
          bucket: bucketLabel,
          category: categoryLabel,
          warning: warningText,
        },
      );
      await openFileSaveDialog(
        csvFile(toCsv(rows, decimalSeparator)),
        taxExportFileName(data.financialYear, exportedOn),
      );
    } catch {
      toast.error(t("insights:india_tax.export_failed"));
    }
  };

  return (
    <div className="flex flex-col gap-4 pb-8">
      <Alert variant="warning">
        <Icons.AlertTriangle className="size-4" />
        <AlertTitle>{t("insights:india_tax.disclaimer_title")}</AlertTitle>
        <AlertDescription>{t("insights:india_tax.disclaimer_body")}</AlertDescription>
      </Alert>

      <Card>
        <CardContent className="grid gap-4 pt-6 sm:grid-cols-3">
          <div className="flex flex-col gap-2">
            <Label htmlFor="india-tax-year">{t("insights:india_tax.financial_year")}</Label>
            <Select
              value={String(financialYear)}
              items={yearItems}
              onValueChange={(value) => {
                if (value) setFinancialYear(Number(value));
              }}
            >
              <SelectTrigger id="india-tax-year">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {years.map((year) => (
                  <SelectItem key={year} value={String(year)}>
                    {financialYearLabel(year)}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>
          <div className="flex flex-col gap-2">
            <Label htmlFor="india-tax-account">{t("insights:india_tax.filter_account")}</Label>
            <Select
              value={accountFilter}
              items={accountItems}
              onValueChange={(value) => {
                if (value) setAccountFilter(value);
              }}
            >
              <SelectTrigger id="india-tax-account">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value={ALL}>{t("insights:india_tax.filter_all_accounts")}</SelectItem>
                {accountOptions.map((account) => (
                  <SelectItem key={account.id} value={account.id}>
                    {account.name}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>
          <div className="flex flex-col gap-2">
            <Label htmlFor="india-tax-category">{t("insights:india_tax.filter_category")}</Label>
            <Select
              value={categoryFilter}
              items={categoryFilterItems}
              onValueChange={(value) => {
                if (value === ALL) setCategoryFilter(ALL);
                else if (value && isTaxCategory(value)) setCategoryFilter(value);
              }}
            >
              <SelectTrigger id="india-tax-category">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value={ALL}>{t("insights:india_tax.filter_all_categories")}</SelectItem>
                {TAX_CATEGORIES.map((category) => (
                  <SelectItem key={category} value={category}>
                    {categoryLabel(category)}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>
          <div className="flex flex-col gap-2">
            <Label htmlFor="india-tax-slab">{t("insights:india_tax.slab_rate")}</Label>
            <Input
              id="india-tax-slab"
              inputMode="decimal"
              value={slabInput}
              onChange={(event) => setSlabInput(event.target.value)}
              onBlur={commitSlabRate}
              onKeyDown={(event) => {
                if (event.key === "Enter") commitSlabRate();
              }}
            />
            <span className="text-muted-foreground text-xs">
              {t("insights:india_tax.slab_rate_hint")}
            </span>
          </div>
          <div className="flex flex-col gap-2">
            <Label htmlFor="india-tax-surcharge">{t("insights:india_tax.surcharge")}</Label>
            <Select
              value={String(saved.surchargeRate)}
              items={surchargeItems}
              onValueChange={(value) => {
                if (value != null) void save({ surchargeRate: Number(value) });
              }}
            >
              <SelectTrigger id="india-tax-surcharge">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {SURCHARGE_RATES.map((rate) => (
                  <SelectItem key={rate} value={String(rate)}>
                    {rate === 0 ? t("insights:india_tax.surcharge_none") : percent(rate)}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
            <span className="text-muted-foreground text-xs">
              {t("insights:india_tax.surcharge_hint")}
            </span>
          </div>
          <div className="flex flex-col justify-start gap-2">
            <Label className="invisible" aria-hidden>
              {t("insights:india_tax.export_button")}
            </Label>
            <Button
              variant="outline"
              disabled={!data}
              onClick={() => void exportReport()}
              className="self-start"
            >
              <Icons.Download className="size-4" />
              {t("insights:india_tax.export_button")}
            </Button>
            <span className="text-muted-foreground text-xs">
              {t("insights:india_tax.export_hint")}
            </span>
          </div>
        </CardContent>
      </Card>

      {isLoading && <Skeleton className="h-64 w-full" />}
      {error && (
        <Alert variant="destructive">
          <AlertTitle>{t("insights:india_tax.error_title")}</AlertTitle>
          <AlertDescription>{error.message}</AlertDescription>
        </Alert>
      )}

      {data && (
        <>
          <Section
            title={t("insights:india_tax.summary_title", {
              year: financialYearLabel(data.financialYear),
              date: data.asOfDate,
            })}
          >
            <div className="max-w-xl text-sm">
              <SummaryRow
                label={t("insights:india_tax.short_term_gain")}
                value={data.totals.shortTermGain}
              />
              <SummaryRow
                label={t("insights:india_tax.long_term_gain")}
                value={data.totals.longTermGain}
              />
              <SummaryRow
                label={t("insights:india_tax.dividend_income")}
                value={data.totals.dividendIncome}
              />
              <SummaryRow
                label={t("insights:india_tax.interest_income")}
                value={data.totals.interestIncome}
              />
              <SummaryRow
                strong
                label={t("insights:india_tax.tax_on_gains")}
                value={data.totals.taxOnGains}
              />
              <SummaryRow
                label={t("insights:india_tax.tax_on_income")}
                value={data.totals.taxOnIncome}
              />
              <SummaryRow label={t("insights:india_tax.surcharge")} value={data.totals.surcharge} />
              <SummaryRow
                label={t("insights:india_tax.cess", {
                  rate: percent(data.cessRate),
                })}
                value={data.totals.cess}
              />
              <SummaryRow
                strong
                label={t("insights:india_tax.total_tax")}
                value={data.totals.totalTax}
              />
              <SummaryRow
                negative
                label={t("insights:india_tax.foreign_tax_credit")}
                value={data.totals.foreignTaxCredit}
              />
              <SummaryRow
                negative
                label={t("insights:india_tax.tax_deducted_in_india")}
                value={data.totals.taxDeductedInIndia}
              />
              <SummaryRow
                strong
                label={t("insights:india_tax.net_tax")}
                value={data.totals.netTax}
              />
              {data.filtered && data.unfilteredNetTax != null && (
                <p className="text-muted-foreground pt-2 text-xs">
                  {t("insights:india_tax.filtered_note")} <Money value={data.unfilteredNetTax} />
                </p>
              )}
              {(data.totals.shortTermLossCarriedForward > 0 ||
                data.totals.longTermLossCarriedForward > 0) && (
                <p className="text-muted-foreground pt-2 text-xs">
                  {t("insights:india_tax.losses_carried_forward")}{" "}
                  <Money value={data.totals.shortTermLossCarriedForward} /> /{" "}
                  <Money value={data.totals.longTermLossCarriedForward} />
                </p>
              )}
            </div>
          </Section>

          {data.warnings.length > 0 && (
            <Section title={t("insights:india_tax.warnings_title")}>
              <ul className="flex list-disc flex-col gap-1 ps-5 text-sm">
                {data.warnings.map((warning, index) => (
                  <li key={`${warning.code}-${index}`}>{warningText(warning)}</li>
                ))}
              </ul>
            </Section>
          )}

          <Section title={t("insights:india_tax.buckets_title")}>
            <Table>
              <TableHeader>
                <TableRow>
                  <TableHead>{t("insights:india_tax.col_category")}</TableHead>
                  <TableHead>{t("insights:india_tax.col_section")}</TableHead>
                  <TableHead className="text-end">{t("insights:india_tax.col_rate")}</TableHead>
                  <TableHead className="text-end">{t("insights:india_tax.col_gains")}</TableHead>
                  <TableHead className="text-end">{t("insights:india_tax.col_losses")}</TableHead>
                  <TableHead className="text-end">{t("insights:india_tax.col_set_off")}</TableHead>
                  <TableHead className="text-end">
                    {t("insights:india_tax.col_exemption")}
                  </TableHead>
                  <TableHead className="text-end">{t("insights:india_tax.col_taxable")}</TableHead>
                  <TableHead className="text-end">{t("insights:india_tax.col_tax")}</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {data.buckets.map((bucket) => (
                  <TableRow key={bucket.bucket}>
                    <TableCell>{bucketLabel(bucket.bucket)}</TableCell>
                    <TableCell>{bucket.section ?? t("insights:india_tax.slab_section")}</TableCell>
                    <TableCell className="text-end">{percent(bucket.rate)}</TableCell>
                    <TableCell className="text-end">
                      <Money value={bucket.gains} />
                    </TableCell>
                    <TableCell className="text-end">
                      <Money value={bucket.losses} />
                    </TableCell>
                    <TableCell className="text-end">
                      <Money value={bucket.lossesSetOff} />
                    </TableCell>
                    <TableCell className="text-end">
                      <Money value={bucket.exemption} />
                    </TableCell>
                    <TableCell className="text-end">
                      <Money value={bucket.taxable} />
                    </TableCell>
                    <TableCell className="text-end">
                      <Money value={bucket.tax} />
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </Section>

          <Section title={t("insights:india_tax.instalments_title")}>
            <p className="text-muted-foreground pb-2 text-xs">
              {t("insights:india_tax.instalments_hint")}
            </p>
            <Table>
              <TableHeader>
                <TableRow>
                  <TableHead>{t("insights:india_tax.col_due_date")}</TableHead>
                  <TableHead className="text-end">
                    {t("insights:india_tax.col_cumulative")}
                  </TableHead>
                  <TableHead className="text-end">{t("insights:india_tax.col_share")}</TableHead>
                  <TableHead className="text-end">
                    {t("insights:india_tax.col_due_by_date")}
                  </TableHead>
                  <TableHead className="text-end">
                    {t("insights:india_tax.col_amount_instalment")}
                  </TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {data.instalments.map((instalment) => (
                  <TableRow key={instalment.dueDate}>
                    <TableCell>{instalment.dueDate}</TableCell>
                    <TableCell className="text-end">
                      <Money value={instalment.cumulativeTax} />
                    </TableCell>
                    <TableCell className="text-end">{percent(instalment.share)}</TableCell>
                    <TableCell className="text-end">
                      <Money value={instalment.dueByDate} />
                    </TableCell>
                    <TableCell className="text-end">
                      <Money value={instalment.amount} />
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </Section>

          <Section title={t("insights:india_tax.accounts_title")}>
            <Table>
              <TableHeader>
                <TableRow>
                  <TableHead>{t("insights:india_tax.col_account")}</TableHead>
                  <TableHead className="text-end">
                    {t("insights:india_tax.short_term_gain")}
                  </TableHead>
                  <TableHead className="text-end">
                    {t("insights:india_tax.long_term_gain")}
                  </TableHead>
                  <TableHead className="text-end">{t("insights:india_tax.col_income")}</TableHead>
                  <TableHead className="text-end">{t("insights:india_tax.col_sales")}</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {data.accounts.map((account) => (
                  <TableRow key={account.accountId}>
                    <TableCell>{account.accountName}</TableCell>
                    <TableCell className="text-end">
                      <Money value={account.shortTermGain} />
                    </TableCell>
                    <TableCell className="text-end">
                      <Money value={account.longTermGain} />
                    </TableCell>
                    <TableCell className="text-end">
                      <Money value={account.income} />
                    </TableCell>
                    <TableCell className="text-end">{account.saleCount}</TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </Section>

          <Section title={t("insights:india_tax.sales_title")}>
            {data.sales.length === 0 ? (
              <p className="text-muted-foreground text-sm">{t("insights:india_tax.no_sales")}</p>
            ) : (
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>{t("insights:india_tax.col_sale_date")}</TableHead>
                    <TableHead>{t("insights:india_tax.col_asset")}</TableHead>
                    <TableHead>{t("insights:india_tax.col_account")}</TableHead>
                    <TableHead>{t("insights:india_tax.col_acquired")}</TableHead>
                    <TableHead>{t("insights:india_tax.col_category")}</TableHead>
                    <TableHead className="text-end">
                      {t("insights:india_tax.col_quantity")}
                    </TableHead>
                    <TableHead className="text-end">
                      {t("insights:india_tax.col_proceeds")}
                    </TableHead>
                    <TableHead className="text-end">{t("insights:india_tax.col_cost")}</TableHead>
                    <TableHead className="text-end">{t("insights:india_tax.col_gain")}</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {data.sales.map((sale, index) => (
                    <TableRow key={`${sale.accountId}-${sale.assetId}-${sale.saleDate}-${index}`}>
                      <TableCell>{sale.saleDate}</TableCell>
                      <TableCell>
                        <span className="font-medium">{sale.symbol}</span>
                        {sale.grandfathered && (
                          <Badge variant="secondary" className="ms-2">
                            {t("insights:india_tax.grandfathered")}
                          </Badge>
                        )}
                      </TableCell>
                      <TableCell>{sale.accountName}</TableCell>
                      <TableCell>{sale.acquiredDate}</TableCell>
                      <TableCell>{bucketLabel(sale.bucket)}</TableCell>
                      <TableCell className="text-end tabular-nums">{sale.quantity}</TableCell>
                      <TableCell className="text-end">
                        <Money value={sale.proceedsInr} />
                      </TableCell>
                      <TableCell className="text-end">
                        <Money value={sale.costInr} />
                      </TableCell>
                      <TableCell className="text-end">
                        <Money value={sale.gainInr} />
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            )}
          </Section>

          <Section title={t("insights:india_tax.income_title")}>
            {data.income.length === 0 ? (
              <p className="text-muted-foreground text-sm">{t("insights:india_tax.no_income")}</p>
            ) : (
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>{t("insights:india_tax.col_date")}</TableHead>
                    <TableHead>{t("insights:india_tax.col_asset")}</TableHead>
                    <TableHead>{t("insights:india_tax.col_account")}</TableHead>
                    <TableHead className="text-end">{t("insights:india_tax.col_amount")}</TableHead>
                    <TableHead className="text-end">
                      {t("insights:india_tax.col_withheld")}
                    </TableHead>
                    <TableHead className="text-end">
                      {t("insights:india_tax.col_indian_tax")}
                    </TableHead>
                    <TableHead className="text-end">{t("insights:india_tax.col_credit")}</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {data.income.map((row, index) => (
                    <TableRow key={`${row.accountId}-${row.symbol}-${row.date}-${index}`}>
                      <TableCell>{row.date}</TableCell>
                      <TableCell>{row.symbol}</TableCell>
                      <TableCell>{row.accountName}</TableCell>
                      <TableCell className="text-end">
                        <Money value={row.amountInr} />
                      </TableCell>
                      <TableCell className="text-end">
                        <Money value={row.taxWithheldInr} />
                      </TableCell>
                      <TableCell className="text-end">
                        <Money value={row.indianTax} />
                      </TableCell>
                      <TableCell className="text-end">
                        <Money value={row.foreignTaxCredit} />
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            )}
          </Section>

          {data.assets.length > 0 && (
            <Section title={t("insights:india_tax.categories_title")}>
              <p className="text-muted-foreground pb-2 text-xs">
                {t("insights:india_tax.categories_hint")}
              </p>
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>{t("insights:india_tax.col_asset")}</TableHead>
                    <TableHead>{t("insights:india_tax.col_category")}</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {data.assets.map((asset) => (
                    <TableRow key={asset.assetId}>
                      <TableCell>
                        <span className="font-medium">{asset.symbol}</span>
                        <span className="text-muted-foreground ms-2 text-xs">{asset.name}</span>
                        {asset.source === "guessed" && (
                          <Badge variant="outline" className="ms-2">
                            {t("insights:india_tax.guessed")}
                          </Badge>
                        )}
                      </TableCell>
                      <TableCell className="min-w-56">
                        <Select
                          value={asset.category}
                          items={categoryItems}
                          onValueChange={(value) => {
                            if (isTaxCategory(value)) void setCategory(asset.assetId, value);
                          }}
                        >
                          <SelectTrigger>
                            <SelectValue />
                          </SelectTrigger>
                          <SelectContent>
                            {TAX_CATEGORIES.map((category) => (
                              <SelectItem key={category} value={category}>
                                {categoryLabel(category)}
                              </SelectItem>
                            ))}
                          </SelectContent>
                        </Select>
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            </Section>
          )}
        </>
      )}
    </div>
  );
}
