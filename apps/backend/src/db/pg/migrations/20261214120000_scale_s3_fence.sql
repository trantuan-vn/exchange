CREATE TABLE sequencer_fence (
    venue_id TEXT NOT NULL REFERENCES venues (id),
    market_group TEXT NOT NULL,
    epoch BIGINT NOT NULL CHECK (epoch >= 0),
    holder TEXT,
    leased_until TIMESTAMPTZ,
    PRIMARY KEY (venue_id, market_group),
    CHECK (
        (epoch = 0 AND holder IS NULL AND leased_until IS NULL)
        OR (epoch > 0 AND holder IS NOT NULL AND leased_until IS NOT NULL)
    )
);

INSERT INTO sequencer_fence (venue_id, market_group, epoch)
SELECT id, 'all', 0 FROM venues;

CREATE TABLE market_seq (
    venue_id TEXT NOT NULL REFERENCES venues (id),
    market_id TEXT NOT NULL REFERENCES markets (id),
    market_seq BIGINT NOT NULL CHECK (market_seq > 0),
    command_id UUID NOT NULL,
    epoch BIGINT NOT NULL CHECK (epoch > 0),
    kind TEXT NOT NULL CHECK (kind IN ('place', 'cancel', 'cancel_all')),
    state TEXT NOT NULL CHECK (state IN ('committed', 'rejected')),
    apply JSONB NOT NULL,
    PRIMARY KEY (venue_id, market_id, market_seq),
    UNIQUE (venue_id, market_id, command_id)
);
