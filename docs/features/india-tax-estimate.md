# Indian tax estimate

The **Tax** tab under Insights estimates the Indian income tax due on the
capital gains, dividends and interest recorded in Wealthfolio for one financial
year (1 April to 31 March). It is an estimate, not tax advice, and the page says
so. It does not file or pay anything.

Code:

- Rules (pure functions):
  `crates/core/src/portfolio/india_tax/india_tax_rules.rs`
- Data gathering: `crates/core/src/portfolio/india_tax/india_tax_service.rs`
- Web API: `POST /api/v1/tax/india/estimate`
  (`apps/server/src/api/india_tax.rs`)
- Desktop command: `get_indian_tax_report`
- Page: `apps/frontend/src/features/india-tax/pages/india-tax-page.tsx`

## Rules applied (tax year 2026-27 onwards)

The Income-tax Act, 2025 replaced the 1961 Act from 1 April 2026. Section
numbers below are from the 2025 Act, with the old 1961 section in brackets. The
same rates applied in FY 2025-26, so older years use the same calculation.

| Bucket                    | When                                                                                                                             | Rate                                  | Section                  |
| ------------------------- | -------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------- | ------------------------ |
| Short-term, listed equity | Listed equity share or equity-oriented fund held 12 months or less                                                               | 20%                                   | 196 (111A)               |
| Long-term, listed equity  | The same, held more than 12 months                                                                                               | 12.5% on gains above ₹1,25,000 a year | 198 (112A)               |
| Long-term, other assets   | Other listed securities after 12 months; foreign shares, unlisted assets and debt funds bought before 1 Apr 2023 after 24 months | 12.5%, no indexation                  | 197 (112)                |
| Short-term, slab rate     | Everything else held for less than its period, and debt funds bought on or after 1 Apr 2023 at any age                           | Your slab rate                        | 76 (50AA) for debt funds |

- **Holding period** (section 2(101)): 12 months for listed securities and units
  of equity-oriented funds, 24 months for everything else. An asset is long-term
  only when held _more than_ the period, so a sale on the anniversary is
  short-term.
- **Debt funds** (section 76, "specified mutual fund"): funds with more than 65%
  in debt and money market instruments. Units bought on or after 1 April 2023
  are always short-term and taxed at the slab rate.
- **Grandfathering**: for listed equity bought before 1 February 2018, the cost
  is the higher of the actual cost and the lower of the 31 January 2018 price
  and the sale value. The 31 January 2018 price is the day's high on NSE/BSE
  quotes, else the close, taken from stored quotes within 7 days before that
  date. If no price is stored, the actual cost is used and the page says so.
- **Set-off**: short-term losses are set off against any gains, highest-rate
  gains first; long-term losses only against long-term gains. What is left is
  shown as a loss to carry forward. The ₹1,25,000 exemption applies after
  set-off.
- **Dividends and interest** are taxed at the slab rate you enter (default 30%).
- **Surcharge**: you pick the rate that fits your total income (none, 10%, 15%
  or 25% in the new regime). It is capped at 15% on equity gains under sections
  196 and 198 and on dividends.
- **Cess**: 4% health and education cess on tax plus surcharge.
- **Section 156 rebate** is not applied, because it cannot be used against
  section 198 gains and the page cannot see your other income.
- **Foreign tax credit** (section 159, Rule 76): tax withheld abroad on a
  dividend is credited up to the Indian tax on that dividend, including
  surcharge and cess. Tax withheld on INR income is treated as tax deducted in
  India (TDS).
- **Exchange rates** (Rule 206): the Act asks for the SBI telegraphic transfer
  buying rate on the last day of the month before the sale (or before the
  dividend). The estimate converts the sale value at that date and the purchase
  cost at the same kind of date before the purchase, as most practitioner guides
  do for foreign shares. It takes the rate from Wealthfolio's market rates,
  which can differ slightly from SBI's.
- **Advance tax** (section 425): by 15 June, 15 September, 15 December and 15
  March you should have paid 15%, 45%, 75% and 100% of the year's tax. No
  interest is charged on a shortfall that comes from capital gains or dividends,
  as long as their tax is paid in a later instalment or by 31 March. So each row
  applies that date's share to the net tax on what was sold or received by then,
  and the 31 March row covers sales after 15 March. The amount column is what
  each instalment adds, assuming the earlier ones were paid; it never goes
  negative when a later loss lowers the tax.
- **Tax withheld**: a TAX activity is matched to a dividend or interest payment
  on the same asset within a few days. Some brokers book withholding on cash
  with no symbol; that is matched only when exactly one payment landed in the
  account that day, and flagged otherwise.

- **Filters**: the page can narrow the estimate to one account and one category.
  The tax is then worked out on that selection alone, with its own loss set-off
  and ₹1.25 lakh exemption, which is right for one person's accounts but only a
  guide for a single category. The whole year's net tax is shown beside it.
  Interest with no asset, such as bank interest, is left out when a category is
  picked.

- **Export**: "Export for accountant" saves everything on the page, for the year
  and filters picked, as one CSV file: the inputs, the summary, the things to
  check, gains by category, advance tax, each account, each sale with its
  amounts in its own currency and the exchange rates used, each dividend and
  interest payment, and each asset's category. Numbers use the decimal mark set
  in Wealthfolio.

## What the estimate leaves out

These are shown on the page where they apply, so nothing is guessed silently:

- Crypto and other virtual digital assets (flat 30%, no set-off) are left out.
- Sales with no matching purchase lot, and amounts with no exchange rate, are
  left out and listed.
- Treaty rate limits on foreign tax credit are not checked, and Form 44 must be
  filed before the return to claim it.
- Losses brought forward from earlier years, the basic exemption limit absorbing
  gains, and marginal relief on surcharge are not modelled.
- Asset categories are guessed from the name, currency and exchange until you
  set them. Your choices are saved in the `india_tax_preferences` setting on
  this device and are not synced.

## Sources

Official:

- Finance Bill 2026, memorandum explaining the provisions:
  https://www.indiabudget.gov.in/doc/memo.pdf (new regime slabs, surcharge and
  its 15% cap, cess)
- Section 198 of the Income-tax Act, 2025:
  https://incometaxindia.gov.in/w/section-198-76
- Income Tax Department, FAQ on advance tax (instalment shares):
  https://www.incometaxindia.gov.in/documents/d/guest/faq-on-advance-tax
- Income Tax Department, Income-tax Act 2025 navigator (maps old sections 111A,
  112 and 112A to 196, 197 and 198): https://incometaxindia.gov.in

Secondary (used for section and rule numbers, checked against each other):

- Section mapping of the 1961 and 2025 Acts: paasa.com
- Rule 206 (old Rule 115) exchange rate dates: TaxGuru, Taxmann, Oquilia
- Debt fund treatment under section 76: TaxGuru
- Section 425 (interest on deferred advance tax, capital gains and dividend
  relief): eztax.in, TaxGuru
