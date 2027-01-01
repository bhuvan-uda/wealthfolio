import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { HoldingType, QuoteMode } from "@/lib/constants";
import type { Holding } from "@/lib/types";
import { TooltipProvider } from "@wealthfolio/ui/components/ui/tooltip";
import type { ReactNode } from "react";

import { HoldingsTable } from "./holdings-table";

vi.mock("@wealthfolio/ui/components/ui/data-table", () => ({
  DataTable: ({
    columns,
    data,
    defaultColumnVisibility,
    pinRowsToTop,
    toolbarActions,
  }: {
    columns: {
      id?: string;
      accessorFn?: (row: Holding, index: number) => unknown;
      cell?: (context: { row: { original: Holding } }) => ReactNode;
      meta?: { label?: string };
      sortingFn?: (
        rowA: { original: Holding },
        rowB: { original: Holding },
        columnId: string,
      ) => number;
      filterFn?: (
        row: { getValue: (id: string) => unknown },
        id: string,
        value: string[],
      ) => boolean;
    }[];
    data: Holding[];
    defaultColumnVisibility?: Record<string, boolean>;
    pinRowsToTop?: (row: Holding) => boolean;
    toolbarActions?: ReactNode;
  }) => {
    const getValue = (id: string) =>
      data[0] == null
        ? undefined
        : columns.find((column) => column.id === id)?.accessorFn?.(data[0], 0);
    const getNumericValue = (id: string) => {
      const value = getValue(id);
      return typeof value === "number" ? value : "";
    };
    const holdingTypeColumn = columns.find((column) => column.id === "holdingType");
    const holdingTypeCell =
      data[0] && holdingTypeColumn?.cell
        ? holdingTypeColumn.cell({ row: { original: data[0] } })
        : null;
    const realizedReturnColumn = columns.find((column) => column.id === "realizedReturn");
    const realizedReturnCell =
      data[0] && realizedReturnColumn?.cell
        ? realizedReturnColumn.cell({ row: { original: data[0] } })
        : null;
    const matchesHoldingType = (value: string) =>
      holdingTypeColumn?.filterFn?.({ getValue: () => getValue("holdingType") }, "holdingType", [
        value,
      ]) ?? false;

    return (
      <div>
        {toolbarActions}
        {data[0] &&
          columns.find((column) => column.id === "symbol")?.cell?.({ row: { original: data[0] } })}
        <div data-testid="column-ids">{columns.map((column) => column.id).join(",")}</div>
        <div data-testid="symbol-name-hidden">
          {String(defaultColumnVisibility?.symbolName === false)}
        </div>
        <div data-testid="closed-cost-basis">{getNumericValue("closedCostBasis")}</div>
        <div data-testid="sale-proceeds">{getNumericValue("saleProceeds")}</div>
        <div data-testid="closing-cash-flow-label">
          {columns.find((column) => column.id === "saleProceeds")?.meta?.label}
        </div>
        <div data-testid="realized-return-cell">{realizedReturnCell}</div>
        <div data-testid="total-return-pct">{getNumericValue("totalReturnPct")}</div>
        <div data-testid="xirr">{getNumericValue("xirr")}</div>
        <div data-testid="sorted-by-total-return-pct">
          {[...data]
            .sort(
              (a, b) =>
                columns
                  .find((column) => column.id === "totalReturnPct")
                  ?.sortingFn?.({ original: a }, { original: b }, "totalReturnPct") ?? 0,
            )
            .map((holding) => holding.id)
            .join(",")}
        </div>
        <div data-testid="income-cell">
          {data[0] &&
            columns
              .find((column) => column.id === "income")
              ?.cell?.({ row: { original: data[0] } })}
        </div>
        <div data-testid="holding-type-cell">{holdingTypeCell}</div>
        <div data-testid="parent-type-match">{matchesHoldingType("FUND") ? "true" : "false"}</div>
        <div data-testid="exact-type-match">
          {matchesHoldingType("FUND_MUTUAL") ? "true" : "false"}
        </div>
        <div data-testid="cash-pinning">{String(data[0] && pinRowsToTop?.(data[0]))}</div>
      </div>
    );
  },
}));

vi.mock("@/components/ticker-avatar", () => ({ TickerAvatar: () => null }));
vi.mock("./cash-holdings-sheet", () => ({
  CashHoldingsSheet: ({ currency, onClose }: { currency: string; onClose: () => void }) => (
    <div role="dialog" aria-label={`Cash (${currency})`}>
      <button onClick={onClose}>Close cash</button>
    </div>
  ),
}));

vi.mock("@/hooks/use-balance-privacy", () => ({
  useBalancePrivacy: () => ({ isBalanceHidden: false }),
}));

vi.mock("@/lib/settings-provider", () => ({
  useSettingsContext: () => ({ settings: { baseCurrency: "USD" } }),
}));

vi.mock("react-router-dom", async (importOriginal) => ({
  ...(await importOriginal<typeof import("react-router-dom")>()),
  useNavigate: () => vi.fn(),
}));

describe("HoldingsTable columns", () => {
  it("uses market columns for open positions", () => {
    render(<HoldingsTable holdings={[]} isLoading={false} visibilityFilters={["open"]} />);

    const columnIds = screen.getByTestId("column-ids").textContent;
    expect(columnIds).toContain("marketPrice");
    expect(columnIds).toContain("marketValue");
    expect(columnIds).not.toContain("saleProceeds");
  });

  it("shows total return percentage as its own column after total return", () => {
    render(<HoldingsTable holdings={[]} isLoading={false} visibilityFilters={["open"]} />);

    expect(screen.getByTestId("column-ids")).toHaveTextContent("totalReturn,totalReturnPct,");
  });

  it("sorts holdings by total return percentage, not amount", () => {
    const security = (id: string, totalReturn: number, totalReturnPct: number): Holding => ({
      id,
      accountId: "account-1",
      holdingType: HoldingType.SECURITY,
      quantity: 1,
      localCurrency: "USD",
      baseCurrency: "USD",
      marketValue: { local: 100, base: 100 },
      totalReturn: { local: totalReturn, base: totalReturn },
      totalReturnPct,
      weight: 0.5,
      asOfDate: "2026-08-20",
    });

    render(
      <HoldingsTable
        holdings={[security("big-amount", 5000, 0.1), security("big-percent", 50, 0.9)]}
        isLoading={false}
        visibilityFilters={["open"]}
      />,
    );

    expect(screen.getByTestId("total-return-pct")).toHaveTextContent("0.1");
    expect(screen.getByTestId("sorted-by-total-return-pct")).toHaveTextContent(
      "big-amount,big-percent",
    );
  });

  it("leaves total return percentage empty for cash", () => {
    const cashHolding: Holding = {
      id: "cash-usd",
      accountId: "account-1",
      holdingType: HoldingType.CASH,
      quantity: 100,
      localCurrency: "USD",
      baseCurrency: "USD",
      marketValue: { local: 100, base: 100 },
      totalReturnPct: 0,
      weight: 0.1,
      asOfDate: "2026-08-20",
    };

    render(
      <HoldingsTable holdings={[cashHolding]} isLoading={false} visibilityFilters={["open"]} />,
    );

    expect(screen.getByTestId("total-return-pct")).toBeEmptyDOMElement();
  });

  it("shows each holding's XIRR right after total return percentage", () => {
    render(<HoldingsTable holdings={[]} isLoading={false} visibilityFilters={["open"]} />);

    expect(screen.getByTestId("column-ids")).toHaveTextContent("totalReturnPct,xirr,");
  });

  it("shows XIRR in the asset's own currency by default", () => {
    const holding: Holding = {
      id: "cad-fund",
      accountId: "account-1",
      holdingType: HoldingType.SECURITY,
      quantity: 1,
      localCurrency: "CAD",
      baseCurrency: "USD",
      marketValue: { local: 100, base: 73 },
      xirr: 0.12,
      xirrBase: 0.08,
      weight: 1,
      asOfDate: "2026-08-20",
    };

    render(<HoldingsTable holdings={[holding]} isLoading={false} visibilityFilters={["open"]} />);
    expect(screen.getByTestId("xirr")).toHaveTextContent("0.12");
  });

  it("leaves XIRR empty for cash and when it can't be worked out", () => {
    const cashHolding: Holding = {
      id: "cash-usd",
      accountId: "account-1",
      holdingType: HoldingType.CASH,
      quantity: 100,
      localCurrency: "USD",
      baseCurrency: "USD",
      marketValue: { local: 100, base: 100 },
      xirr: 0.05,
      xirrBase: 0.05,
      weight: 0.1,
      asOfDate: "2026-08-20",
    };
    const { unmount } = render(
      <HoldingsTable holdings={[cashHolding]} isLoading={false} visibilityFilters={["open"]} />,
    );
    expect(screen.getByTestId("xirr")).toBeEmptyDOMElement();
    unmount();

    const noRate: Holding = {
      ...cashHolding,
      id: "no-rate",
      holdingType: HoldingType.SECURITY,
      xirr: null,
      xirrBase: null,
    };
    render(<HoldingsTable holdings={[noRate]} isLoading={false} visibilityFilters={["open"]} />);
    expect(screen.getByTestId("xirr")).toBeEmptyDOMElement();
  });
  it.each([
    { local: null, base: 0, assetDisplay: "—", baseDisplay: "0.00" },
    { local: 0, base: null, assetDisplay: "0.00", baseDisplay: "—" },
  ])(
    "distinguishes unavailable income from zero in both currencies ($local, $base)",
    ({ local, base, assetDisplay, baseDisplay }) => {
      const holding: Holding = {
        id: "open-position",
        accountId: "account-1",
        holdingType: HoldingType.SECURITY,
        isClosed: false,
        quantity: 1,
        localCurrency: "CAD",
        baseCurrency: "USD",
        marketValue: { local: 100, base: 75 },
        income: { local, base },
        weight: 1,
        asOfDate: "2026-12-08",
      };

      render(
        <TooltipProvider>
          <HoldingsTable holdings={[holding]} isLoading={false} visibilityFilters={["open"]} />
        </TooltipProvider>,
      );

      expect(screen.getByTestId("income-cell")).toHaveTextContent(assetDisplay);
      fireEvent.click(screen.getByRole("button", { name: "Show values in Base Currency" }));
      expect(screen.getByTestId("income-cell")).toHaveTextContent(baseDisplay);
    },
  );

  it("uses realized-performance columns for closed positions", () => {
    render(<HoldingsTable holdings={[]} isLoading={false} visibilityFilters={["closed"]} />);

    expect(screen.getByTestId("column-ids")).toHaveTextContent(
      [
        "symbol",
        "closedCostBasis",
        "saleProceeds",
        "closedRealizedPnl",
        "realizedReturn",
        "symbolName",
        "xirr",
        "holdingType",
        "currency",
        "actions",
      ].join(","),
    );
    expect(screen.getByTestId("symbol-name-hidden")).toHaveTextContent("true");
  });

  it("derives closing cash flow from disposed cost basis and realized gain", () => {
    const holding: Holding = {
      id: "closed-position",
      accountId: "account-1",
      holdingType: HoldingType.SECURITY,
      isClosed: true,
      quantity: 0,
      localCurrency: "USD",
      baseCurrency: "USD",
      marketValue: { local: 0, base: 0 },
      costBasis: { local: 0, base: 0 },
      returnBasis: { local: 100, base: 125 },
      realizedGain: { local: 20, base: 25 },
      weight: 0,
      asOfDate: "2026-08-18",
    };

    render(<HoldingsTable holdings={[holding]} isLoading={false} visibilityFilters={["closed"]} />);

    expect(screen.getByTestId("closed-cost-basis")).toHaveTextContent("125");
    expect(screen.getByTestId("sale-proceeds")).toHaveTextContent("150");
    expect(screen.getByTestId("closing-cash-flow-label")).toHaveTextContent("Closing Cash Flow");
    expect(screen.getByTestId("realized-return-cell")).toHaveTextContent("—");
  });

  it("keeps the closing cash flow signed for a closed short position", () => {
    const holding: Holding = {
      id: "closed-short-position",
      accountId: "account-1",
      holdingType: HoldingType.SECURITY,
      isClosed: true,
      quantity: 0,
      localCurrency: "USD",
      baseCurrency: "USD",
      marketValue: { local: 0, base: 0 },
      costBasis: { local: 0, base: 0 },
      returnBasis: { local: -1000, base: -1000 },
      realizedGain: { local: 200, base: 200 },
      realizedGainPct: 0.2,
      weight: 0,
      asOfDate: "2026-08-18",
    };

    render(<HoldingsTable holdings={[holding]} isLoading={false} visibilityFilters={["closed"]} />);

    expect(screen.getByTestId("closed-cost-basis")).toHaveTextContent("-1000");
    expect(screen.getByTestId("sale-proceeds")).toHaveTextContent("-800");
  });

  it("renders a localized asset type and matches its taxonomy key exactly", () => {
    const holding: Holding = {
      id: "mutual-fund",
      accountId: "account-1",
      holdingType: HoldingType.SECURITY,
      quantity: 1,
      localCurrency: "USD",
      baseCurrency: "USD",
      marketValue: { local: 100, base: 100 },
      weight: 1,
      asOfDate: "2026-08-18",
      instrument: {
        id: "asset-mutual-fund",
        symbol: "FUND",
        currency: "USD",
        quoteMode: QuoteMode.MARKET,
        classifications: {
          assetType: {
            id: "FUND_MUTUAL",
            taxonomyId: "instrument_type",
            name: "Mutual Fund",
            key: "FUND_MUTUAL",
            color: "#000000",
            sortOrder: 1,
            createdAt: "2026-08-18",
            updatedAt: "2026-08-18",
          },
          assetClasses: [],
          sectors: [],
          regions: [],
          customGroups: [],
        },
      },
    };

    render(<HoldingsTable holdings={[holding]} isLoading={false} visibilityFilters={["open"]} />);

    expect(screen.getByTestId("holding-type-cell")).toHaveTextContent("Mutual Fund");
    expect(screen.getByTestId("parent-type-match")).toHaveTextContent("false");
    expect(screen.getByTestId("exact-type-match")).toHaveTextContent("true");
  });

  it("keeps cash sortable and opens its account breakdown", () => {
    const cashHolding: Holding = {
      id: "cash-usd",
      accountId: "account-1",
      holdingType: HoldingType.CASH,
      quantity: 100,
      localCurrency: "USD",
      baseCurrency: "USD",
      marketValue: { local: 100, base: 100 },
      weight: 0.1,
      asOfDate: "2026-08-20",
    };

    render(
      <HoldingsTable holdings={[cashHolding]} isLoading={false} visibilityFilters={["open"]} />,
    );

    expect(screen.getByTestId("cash-pinning")).toHaveTextContent("undefined");
    fireEvent.click(screen.getByRole("button", { name: "Details for Cash (USD)" }));
    expect(screen.getByRole("dialog", { name: "Cash (USD)" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Close cash" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("does not reopen cash details when a removed balance returns", () => {
    const cash: Holding = {
      id: "cash-usd",
      accountId: "account-1",
      holdingType: HoldingType.CASH,
      quantity: 100,
      localCurrency: "USD",
      baseCurrency: "USD",
      marketValue: { local: 100, base: 100 },
      weight: 0.1,
      asOfDate: "2026-08-20",
    };
    const view = (holdings: Holding[]) => <HoldingsTable holdings={holdings} isLoading={false} />;
    const { rerender } = render(view([cash]));
    fireEvent.click(screen.getByRole("button", { name: "Details for Cash (USD)" }));
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    rerender(view([]));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    rerender(view([cash]));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Details for Cash (USD)" }));
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });
});
