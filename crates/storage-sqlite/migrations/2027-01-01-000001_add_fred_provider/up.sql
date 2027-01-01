-- FRED (Federal Reserve Economic Data) consumer price indices, charted as
-- inflation beside a portfolio on the Performance page. Not a quote provider:
-- no asset syncs through it. Disabled until the user turns it on and adds a
-- free FRED API key.
INSERT OR IGNORE INTO market_data_providers (id, name, description, url, priority, enabled, logo_filename, last_synced_at, last_sync_status, last_sync_error)
VALUES
    ('FRED', 'FRED', 'Consumer price indices from FRED (Federal Reserve Economic Data, St. Louis Fed), charted as inflation on the Performance page. Used only for the India CPI and US CPI benchmarks; prices no assets. Needs a free FRED API key.', 'https://fred.stlouisfed.org/docs/api/api_key.html', 16, FALSE, NULL, NULL, NULL, NULL);
