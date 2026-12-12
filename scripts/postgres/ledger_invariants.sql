-- Rows here are ledger invariant violations. An empty result is success.
SELECT 'unbalanced_tx' AS check_name, tx_id::text AS left_id, token_ticker AS right_id
FROM (
    SELECT tx_id, token_ticker
    FROM ledger_entries
    GROUP BY tx_id, token_ticker
    HAVING SUM(debit) <> SUM(credit)
) unbalanced
UNION ALL
-- Phase C 1: available, locked and withdrawing each equal the ledger.
SELECT 'projection' AS check_name,
       COALESCE(sums.account_id, projections.account_id)::text,
       COALESCE(sums.token_ticker, projections.token_ticker)
FROM (
    SELECT le.owner_account_id AS account_id,
           le.token_ticker,
           SUM(CASE
               WHEN ac.kind = 'house' AND le.account = 'house' THEN le.credit - le.debit
               WHEN ac.kind <> 'house' AND le.account = 'client_available' THEN le.credit - le.debit
               ELSE 0 END) AS available,
           SUM(CASE
               WHEN ac.kind = 'house' AND le.account = 'house_locked' THEN le.credit - le.debit
               WHEN ac.kind <> 'house' AND le.account = 'client_locked' THEN le.credit - le.debit
               ELSE 0 END) AS locked,
           SUM(CASE WHEN le.account = 'withdrawal_broadcast' THEN le.credit - le.debit ELSE 0 END) AS withdrawing
    FROM ledger_entries le
    JOIN accounts ac ON ac.id = le.owner_account_id
    WHERE le.account IN ('client_available', 'client_locked', 'withdrawal_broadcast', 'house', 'house_locked')
    GROUP BY le.owner_account_id, le.token_ticker
) sums
FULL OUTER JOIN balance_projections projections
    ON projections.account_id = sums.account_id
   AND projections.token_ticker = sums.token_ticker
WHERE COALESCE(sums.available, 0) <> COALESCE(projections.available, 0)
   OR COALESCE(sums.locked, 0) <> COALESCE(projections.locked, 0)
   OR COALESCE(sums.withdrawing, 0) <> COALESCE(projections.withdrawing, 0)
UNION ALL
-- Phase C 2: locked = open-order reserve + withdrawals that still hold their lock (spec C 5.4).
SELECT 'locked_vs_orders_and_withdrawals' AS check_name,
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
        UNION ALL
        SELECT w.account_id,
               w.token_ticker AS token,
               w.amount AS reserve
        FROM withdrawal_requests w
        WHERE w.status IN ('requested', 'awaiting_approval', 'needs_liquidity', 'approved', 'signed', 'dead')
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
  AND (o.device_id IS NULL OR o.client_ip IS NULL OR o.source IS NULL)
UNION ALL
-- Phase C 2b: withdrawing = broadcast requests of the same owner and token.
SELECT 'withdrawing_vs_requests' AS check_name,
       COALESCE(broadcast.account_id, projections.account_id)::text,
       COALESCE(broadcast.token_ticker, projections.token_ticker)
FROM (
    SELECT account_id, token_ticker, SUM(amount) AS amount
    FROM withdrawal_requests
    WHERE status = 'broadcast'
    GROUP BY account_id, token_ticker
) broadcast
FULL OUTER JOIN (
    SELECT account_id, token_ticker, withdrawing
    FROM balance_projections
    WHERE withdrawing <> 0
) projections ON projections.account_id = broadcast.account_id AND projections.token_ticker = broadcast.token_ticker
WHERE COALESCE(broadcast.amount, 0) <> COALESCE(projections.withdrawing, 0)
UNION ALL
-- Phase C 3: a credited client deposit has exactly one deposit_credit and no suspense left.
SELECT 'credited_deposit' AS check_name, ct.id::text, ct.token_ticker
FROM chain_transfers ct
LEFT JOIN (
    SELECT chain_transfer_id,
           COUNT(*) FILTER (WHERE business_code = 'deposit_credit' AND account = 'client_available') AS credits,
           COALESCE(SUM(credit - debit) FILTER (WHERE account = 'suspense'), 0) AS suspense
    FROM ledger_entries
    WHERE chain_transfer_id IS NOT NULL
    GROUP BY chain_transfer_id
) posted ON posted.chain_transfer_id = ct.id
WHERE ct.status = 'credited'
  AND ct.account_id IS NOT NULL
  AND (COALESCE(posted.credits, 0) <> 1 OR COALESCE(posted.suspense, 0) > 0)
UNION ALL
-- Phase C 4: a final chain withdrawal moved exactly its amount out of client_custody.
-- One hash per attempt is enforced by the single withdrawal_attempts.tx_hash column and UNIQUE (tx_hash).
SELECT 'final_withdrawal' AS check_name, w.id::text, w.amount::text
FROM withdrawal_requests w
LEFT JOIN (
    SELECT withdrawal_id, SUM(credit - debit) AS released
    FROM ledger_entries
    WHERE account = 'client_custody'
      AND business_code IN ('withdrawal_final', 'withdrawal_final_reverse')
      AND withdrawal_id IS NOT NULL
    GROUP BY withdrawal_id
) posted ON posted.withdrawal_id = w.id
WHERE w.status = 'final'
  AND w.token_ticker <> 'VND'
  AND COALESCE(posted.released, 0) <> w.amount
UNION ALL
-- Phase C 5: shortfall never has more credit than debit for one owner and token.
SELECT 'shortfall_overclosed' AS check_name, owner_account_id::text, token_ticker
FROM ledger_entries
WHERE account = 'shortfall'
GROUP BY owner_account_id, token_ticker
HAVING SUM(credit) > SUM(debit)
UNION ALL
-- Phase C 6: every vn withdrawal carries device and client IP.
SELECT 'vn_withdrawal_origin' AS check_name, w.id::text, w.account_id::text
FROM withdrawal_requests w
WHERE w.venue_id = 'vn'
  AND (w.device_id IS NULL OR w.client_ip IS NULL)
UNION ALL
-- Phase C 7: no bank_client balance on vn before the three bank accounts exist.
SELECT 'bank_client_without_accounts' AS check_name, le.venue_id, le.token_ticker
FROM ledger_entries le
WHERE le.venue_id = 'vn' AND le.account = 'bank_client'
GROUP BY le.venue_id, le.token_ticker
HAVING SUM(le.debit - le.credit) <> 0
   AND (SELECT COUNT(DISTINCT purpose) FROM venue_bank_accounts WHERE venue_id = 'vn') < 3
UNION ALL
-- Phase D 1: a VND sweep must not debit bank_fee_tax for more than the fee or tax account earned.
SELECT 'sweep_exceeds_collected' AS check_name, venue_id, token_ticker
FROM (
    SELECT venue_id,
           token_ticker,
           SUM(CASE WHEN account = 'bank_fee_tax' AND business_code = 'fee_sweep' THEN debit - credit ELSE 0 END) AS fee_swept,
           SUM(CASE WHEN account = 'fee' THEN credit - debit ELSE 0 END) AS fee_earned,
           SUM(CASE WHEN account = 'bank_fee_tax' AND business_code = 'tax_sweep' THEN debit - credit ELSE 0 END) AS tax_swept,
           SUM(CASE WHEN account = 'tax' THEN credit - debit ELSE 0 END) AS tax_earned
    FROM ledger_entries
    WHERE token_ticker = 'VND'
    GROUP BY venue_id, token_ticker
) totals
WHERE fee_swept > fee_earned OR tax_swept > tax_earned
UNION ALL
-- Phase D 2: a posted sweep has one balanced ledger transaction for its amount.
SELECT 'sweep_posted_unbalanced' AS check_name, r.id::text, r.amount::text
FROM sweep_requests r
WHERE r.status = 'posted'
  AND (
      r.tx_id IS NULL
      OR NOT EXISTS (
          SELECT 1
          FROM ledger_entries e
          WHERE e.tx_id = r.tx_id
          GROUP BY e.tx_id
          HAVING SUM(e.debit) = SUM(e.credit)
             AND SUM(e.debit) = r.amount
      )
  )
UNION ALL
-- Phase D 3: close_only only while the account is restricted.
SELECT 'close_only_status' AS check_name, id::text, status::text
FROM accounts
WHERE close_only AND status <> 'restricted'
UNION ALL
-- Phase D 4: a vn market that reached trading through apply_market_status has a listing notice.
SELECT 'listing_without_notice' AS check_name, m.id, m.venue_id
FROM markets m
WHERE m.venue_id = 'vn'
  AND m.status = 'trading'
  AND EXISTS (SELECT 1 FROM market_status_events e WHERE e.market_id = m.id)
  AND NOT EXISTS (SELECT 1 FROM listing_notices n WHERE n.market_id = m.id)
UNION ALL
-- Phase D 5: an issued procedure names the Ministry of Finance opinion.
SELECT 'issued_without_mof' AS check_name, id::text, code
FROM procedure_versions
WHERE status = 'issued' AND mof_opinion_ref IS NULL
UNION ALL
SELECT 'house_on_client_book' AS check_name, a.id::text, le.token_ticker
FROM ledger_entries le
JOIN accounts a ON a.id = le.owner_account_id
WHERE a.kind = 'house' AND le.account IN ('client_available', 'client_locked')
GROUP BY a.id, le.token_ticker
HAVING SUM(le.credit - le.debit) <> 0
UNION ALL
SELECT 'customer_on_house_book' AS check_name, a.id::text, le.token_ticker
FROM ledger_entries le
JOIN accounts a ON a.id = le.owner_account_id
WHERE a.kind = 'customer' AND le.account IN ('house', 'house_locked')
GROUP BY a.id, le.token_ticker
HAVING SUM(le.credit - le.debit) <> 0
UNION ALL
SELECT 'house_count' AS check_name, v.venue_id, ''
FROM venue_controls v
WHERE v.house_enabled
  AND (SELECT COUNT(*) FROM accounts a WHERE a.venue_id = v.venue_id AND a.kind = 'house') <> 1
UNION ALL
SELECT 'trading_without_go_live' AS check_name, m.id, m.venue_id
FROM markets m
JOIN venue_controls v ON v.venue_id = m.venue_id
WHERE v.pilot_open AND m.status = 'trading'
  AND NOT EXISTS (SELECT 1 FROM go_live_events g WHERE g.market_id = m.id)
UNION ALL
SELECT 'sealed_book_count' AS check_name, v.id, ''
FROM venues v
WHERE v.sealed_at IS NOT NULL
  AND (SELECT COUNT(*) FROM venues s WHERE s.sealed_at IS NOT NULL) <> 1
UNION ALL
SELECT 'session_venue' AS check_name, s.id::text, s.venue_id
FROM sessions s
JOIN accounts a ON a.id = s.account_id
WHERE s.venue_id <> a.venue_id
UNION ALL
SELECT 'api_key_venue' AS check_name, k.id::text, k.venue_id
FROM api_keys k
JOIN accounts a ON a.id = k.account_id
WHERE k.venue_id <> a.venue_id
UNION ALL
SELECT 'ledger_venue' AS check_name, le.id::text, le.venue_id
FROM ledger_entries le
JOIN accounts a ON a.id = le.owner_account_id
WHERE le.venue_id <> a.venue_id
UNION ALL
SELECT 'bank_on_crypto_quote' AS check_name, le.id::text, le.account::text
FROM ledger_entries le
JOIN venues v ON v.id = le.venue_id
WHERE v.quote_kind = 'crypto'
  AND le.account IN ('bank_client', 'bank_house', 'bank_fee_tax')
UNION ALL
SELECT 'foreign_quote' AS check_name, m.id, m.quote_ticker
FROM markets m
JOIN venues v ON v.id = m.venue_id
WHERE v.regime = 'licensed_foreign'
  AND (m.quote_ticker <> v.quote_ticker OR m.investor_scope = 'foreign_only')
UNION ALL
SELECT 'foreign_tax_without_policy' AS check_name, le.id::text, le.venue_id
FROM ledger_entries le
JOIN venues v ON v.id = le.venue_id
WHERE v.regime = 'licensed_foreign'
  AND le.account = 'tax'
  AND NOT EXISTS (
      SELECT 1 FROM tax_policies p
      WHERE p.venue_id = v.id AND p.bps > 0 AND p.effective_at <= le.created_at
  )
UNION ALL
SELECT 'vn_external_mirror' AS check_name, p.id::text, p.venue_id
FROM liquidity_permits p
JOIN venues v ON v.id = p.venue_id
WHERE v.regime = 'vn' AND p.mode = 'external_reference'
