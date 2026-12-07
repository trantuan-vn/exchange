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
        JOIN accounts a ON a.id = o.account_id
        JOIN markets m ON m.id = o.market_id AND m.venue_id = a.venue_id
        JOIN tokens t ON t.ticker = m.base_ticker
        WHERE o.status IN ('pending', 'partially_filled') AND o.side = 'buy'
        UNION ALL
        SELECT o.account_id,
               m.base_ticker AS token,
               (o.size - o.filled_size) AS reserve
        FROM orders o
        JOIN accounts a ON a.id = o.account_id
        JOIN markets m ON m.id = o.market_id AND m.venue_id = a.venue_id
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
  )
UNION ALL
-- Phase B 1: each withholding equals the ledger's tax_withholding credit for its trade.
SELECT 'tax_withholding_ledger' AS check_name, w.trade_id::text, w.tax_amount::text
FROM tax_withholdings w
LEFT JOIN (
    SELECT trade_id, SUM(credit) AS credit
    FROM ledger_entries
    WHERE business_code = 'tax_withholding' AND trade_id IS NOT NULL
    GROUP BY trade_id
) posted ON posted.trade_id = w.trade_id
WHERE COALESCE(posted.credit, 0) <> w.tax_amount
UNION ALL
-- Phase B 2: a taxed slice has exactly one tax line and a withholding seller; an untaxed slice has none.
SELECT 'tax_withholding_presence' AS check_name, tr.id::text, tr.tax_amount::text
FROM trades tr
LEFT JOIN accounts seller ON seller.id = tr.seller_account_id
LEFT JOIN parties seller_party ON seller_party.id = seller.party_id
LEFT JOIN (
    SELECT trade_id, COUNT(*) AS lines
    FROM ledger_entries
    WHERE account = 'tax' AND business_code = 'tax_withholding' AND trade_id IS NOT NULL
    GROUP BY trade_id
) tax_lines ON tax_lines.trade_id = tr.id
WHERE (
        tr.tax_amount > 0
        AND (
            COALESCE(tax_lines.lines, 0) <> 1
            OR seller_party.kind IS NULL
            OR seller_party.kind = 'vn_organization'
        )
    )
   OR (tr.tax_amount = 0 AND COALESCE(tax_lines.lines, 0) <> 0)
UNION ALL
-- Phase B 3: a vn_organization sale has no tax line and disposals whose proceeds sum to pay - fee - VAT.
SELECT 'vn_org_disposal' AS check_name, tr.id::text, tr.seller_account_id::text
FROM trades tr
JOIN accounts seller ON seller.id = tr.seller_account_id
JOIN parties seller_party ON seller_party.id = seller.party_id AND seller_party.kind = 'vn_organization'
LEFT JOIN (
    SELECT trade_id, account_id, SUM(proceeds_quote) AS proceeds
    FROM tax_lot_disposals
    GROUP BY trade_id, account_id
) disposed ON disposed.trade_id = tr.id AND disposed.account_id = tr.seller_account_id
WHERE tr.tax_amount <> 0
   OR EXISTS (SELECT 1 FROM ledger_entries le WHERE le.trade_id = tr.id AND le.account = 'tax')
   OR disposed.proceeds IS NULL
   OR disposed.proceeds <> tr.quote_amount - tr.seller_fee - tr.seller_vat
UNION ALL
-- Phase B 4: every vn order carries device, client IP and source. vn rows only exist after the phase B migration.
SELECT 'vn_order_origin' AS check_name, o.id::text, o.account_id::text
FROM orders o
JOIN accounts a ON a.id = o.account_id AND a.venue_id = 'vn'
WHERE o.status IS NOT NULL
  AND (o.device_id IS NULL OR o.client_ip IS NULL OR o.source IS NULL);
