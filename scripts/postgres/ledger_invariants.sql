-- Rows here are ledger invariant violations. An empty result is success.
SELECT 'unbalanced_tx' AS check_name, tx_id::text AS left_id, token_ticker AS right_id
FROM (
    SELECT tx_id, token_ticker
    FROM ledger_entries
    GROUP BY tx_id, token_ticker
    HAVING SUM(debit) <> SUM(credit)
) unbalanced
UNION ALL
SELECT 'projection' AS check_name,
       COALESCE(sums.account_id, projections.account_id)::text,
       COALESCE(sums.token_ticker, projections.token_ticker)
FROM (
    SELECT owner_account_id AS account_id,
           token_ticker,
           SUM(CASE WHEN account = 'client_available' THEN credit - debit ELSE 0 END) AS available,
           SUM(CASE WHEN account = 'client_locked' THEN credit - debit ELSE 0 END) AS locked
    FROM ledger_entries
    WHERE account IN ('client_available', 'client_locked')
    GROUP BY owner_account_id, token_ticker
) sums
FULL OUTER JOIN balance_projections projections
    ON projections.account_id = sums.account_id
   AND projections.token_ticker = sums.token_ticker
WHERE COALESCE(sums.available, 0) <> COALESCE(projections.available, 0)
   OR COALESCE(sums.locked, 0) <> COALESCE(projections.locked, 0)
UNION ALL
SELECT 'locked_vs_orders' AS check_name,
       COALESCE(needed.account_id, locked.account_id)::text,
       COALESCE(needed.token, locked.token)
FROM (
    SELECT account_id, token, SUM(reserve) AS reserve
    FROM (
        SELECT o.account_id,
               m.quote_ticker AS token,
               trunc(o.price * o.size / power(10::numeric, t.decimals), 0)
               - COALESCE((
                   SELECT SUM(trunc(o.price * tr.size / power(10::numeric, t.decimals), 0))
                   FROM trades tr
                   WHERE tr.buyer_order_id = o.id
               ), 0) AS reserve
        FROM orders o
        JOIN accounts a ON a.id = o.account_id AND a.venue_id = 'internal'
        JOIN markets m ON m.id = o.market_id
        JOIN tokens t ON t.ticker = m.base_ticker
        WHERE o.status IN ('pending', 'partially_filled') AND o.side = 'buy'
        UNION ALL
        SELECT o.account_id,
               m.base_ticker AS token,
               (o.size - o.filled_size) AS reserve
        FROM orders o
        JOIN accounts a ON a.id = o.account_id AND a.venue_id = 'internal'
        JOIN markets m ON m.id = o.market_id
        WHERE o.status IN ('pending', 'partially_filled') AND o.side = 'sell'
    ) parts
    GROUP BY account_id, token
) needed
FULL OUTER JOIN (
    SELECT account_id, token_ticker AS token, locked
    FROM balance_projections
    WHERE locked <> 0
) locked ON locked.account_id = needed.account_id AND locked.token = needed.token
WHERE COALESCE(needed.reserve, 0) <> COALESCE(locked.locked, 0)
UNION ALL
SELECT 'dangling_received' AS check_name, e.command_id::text, ''
FROM engine_events e
WHERE e.state = 'received'
  AND NOT EXISTS (
      SELECT 1 FROM engine_events terminal
      WHERE terminal.command_id = e.command_id
        AND terminal.state IN ('committed', 'rejected')
  );
