import type { PerformanceResult, ReturnData } from "@/lib/types";

export type PerformanceMetric = "twr" | "irr" | "valueReturn" | "volatility" | "drawdown";

export interface ComparablePerformanceSeries extends PerformanceResult {
  id: string;
  name: string;
}

export interface ComparableChartDataItem {
  id: string;
  name: string;
  returns: ReturnData[];
}

type ChartSeriesGroup = "marketComparison" | "valueReturn";

const ONE = 1;

function chartSeriesGroupForMetric(
  result: PerformanceResult,
  metric: PerformanceMetric,
): ChartSeriesGroup | null {
  if (!result.series.length) return null;

  if (metric === "twr") {
    if (result.mode === "timeWeighted" && result.returns.twr != null) {
      return "marketComparison";
    }
    if (result.mode === "symbolPriceBased" && result.returns.valueReturn != null) {
      return "marketComparison";
    }
    return null;
  }

  if (metric === "valueReturn") {
    if (result.mode === "valueReturn" && result.returns.valueReturn != null) {
      return "valueReturn";
    }
    if (result.mode === "symbolPriceBased" && result.returns.valueReturn != null) {
      return "valueReturn";
    }
  }

  return null;
}

interface ChartablePoints {
  item: ComparablePerformanceSeries;
  points: ReturnData[];
}

/** Finite points in date order, or null when fewer than two remain to draw a line. */
function chartablePoints(item: ComparablePerformanceSeries): ChartablePoints | null {
  const points = item.series
    .map((point) => ({ date: point.date, value: Number(point.value) }))
    .filter((point) => Number.isFinite(point.value))
    .sort((a, b) => a.date.localeCompare(b.date));
  return points.length >= 2 ? { item, points } : null;
}

function spansOverlap(a: ReturnData[], b: ReturnData[]): boolean {
  return a[0].date <= b[b.length - 1].date && b[0].date <= a[a.length - 1].date;
}

/**
 * The anchor, then every other series whose dates overlap its span. Series that
 * start later than others are kept: each line begins on its own first date.
 */
function selectComparableSeries(
  series: ComparablePerformanceSeries[],
  selectedItemId: string | null,
): ChartablePoints[] {
  if (!series.length) return [];

  const anchorItem = selectedItemId
    ? (series.find((item) => item.id === selectedItemId) ?? series[0])
    : series[0];
  const anchor = anchorItem ? chartablePoints(anchorItem) : null;
  if (!anchor) return [];

  const others = series
    .filter((item) => item.id !== anchor.item.id)
    .map(chartablePoints)
    .filter(
      (entry): entry is ChartablePoints =>
        entry !== null && spansOverlap(anchor.points, entry.points),
    );

  return [anchor, ...others];
}

/**
 * Cumulative returns counted from the series' own first point, on every chart
 * date from that point to its last. A date the series has no point for (a
 * benchmark's weekend, say) repeats its previous value, so tooltips and the
 * scrubbed values still list the line.
 */
function rebaseSeriesFromOwnStart(points: ReturnData[], dates: string[]): ReturnData[] | null {
  const base = ONE + Number(points[0].value);
  if (!Number.isFinite(base) || base === 0) return null;

  const valuesByDate = new Map(points.map((point) => [point.date, Number(point.value)]));
  const firstDate = points[0].date;
  const lastDate = points[points.length - 1].date;
  const rebased: ReturnData[] = [];
  let current = Number(points[0].value);
  for (const date of dates) {
    if (date < firstDate || date > lastDate) continue;
    current = valuesByDate.get(date) ?? current;
    rebased.push({ date, value: (ONE + current) / base - ONE });
  }
  return rebased;
}

export function comparablePerformanceChartData(
  performanceData: (ComparablePerformanceSeries | null)[] | undefined,
  metric: PerformanceMetric,
  selectedItemId: string | null,
): ComparableChartDataItem[] {
  if (metric !== "twr" && metric !== "valueReturn") return [];
  if (!performanceData) return [];

  const candidates = performanceData
    .filter(
      (item): item is ComparablePerformanceSeries =>
        item !== null && typeof item.id === "string" && Array.isArray(item.series),
    )
    .map((item) => ({
      item,
      group: chartSeriesGroupForMetric(item, metric),
    }))
    .filter(
      (entry): entry is { item: ComparablePerformanceSeries; group: ChartSeriesGroup } =>
        entry.group !== null,
    );

  const selectedGroup = selectedItemId
    ? candidates.find((entry) => entry.item.id === selectedItemId)?.group
    : candidates[0]?.group;
  if (!selectedGroup) return [];

  const comparableSeries = candidates
    .filter((entry) => entry.group === selectedGroup)
    .map(({ item }) => item);
  const selectedComparableSeries = selectComparableSeries(comparableSeries, selectedItemId);
  if (!selectedComparableSeries.length) return [];

  // The chart runs from the earliest line's first date; later lines join on their own.
  const chartDates = [
    ...new Set(selectedComparableSeries.flatMap(({ points }) => points.map((point) => point.date))),
  ].sort((a, b) => a.localeCompare(b));

  return selectedComparableSeries.flatMap(({ item, points }) => {
    const returns = rebaseSeriesFromOwnStart(points, chartDates);
    if (!returns) return [];
    return {
      id: item.id,
      name: item.name,
      returns,
    };
  });
}

/**
 * Earliest start represented by the given results. Call with loaded all-time
 * results to anchor the custom-range calendar without changing the ALL sentinel
 * kept in selection state.
 */
export function earliestPerformanceStartDate(
  results: (PerformanceResult | null | undefined)[] | null | undefined,
): Date | undefined {
  let earliestMs: number | undefined;
  for (const result of results ?? []) {
    const iso = result?.period?.startDate ?? result?.series?.[0]?.date;
    if (!iso) continue;
    const ms = new Date(`${iso.slice(0, 10)}T00:00:00`).getTime();
    if (Number.isNaN(ms)) continue;
    if (earliestMs === undefined || ms < earliestMs) {
      earliestMs = ms;
    }
  }
  return earliestMs === undefined ? undefined : new Date(earliestMs);
}
