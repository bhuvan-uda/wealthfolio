import { invoke, logger } from "#platform";
import type { IndianTaxReport, IndianTaxRequest } from "../types";

export const getIndianTaxReport = async (request: IndianTaxRequest): Promise<IndianTaxReport> => {
  try {
    return await invoke<IndianTaxReport>("get_indian_tax_report", { request });
  } catch (error) {
    logger.error("Error fetching the Indian tax estimate.");
    throw error;
  }
};
