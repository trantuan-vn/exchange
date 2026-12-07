-- Server-assigned order source, kept from `received` so a replayed vn place can fill `orders.source`.
ALTER TABLE engine_events
    ADD COLUMN source TEXT CHECK (source IN ('ui', 'api', 'house_bot'));
