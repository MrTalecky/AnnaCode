
Build the chart from the supplied data. Use sample values only when the user requests an illustration. Label the axes with units in the user's language. A standalone chart can use caption.complete true. Add a takeaway only for a new finding or an explicit question.

Use a common baseline for grouped bars and preserve comparable units. For scatter, keep real paired coordinates and avoid suggesting causation from a visual association. Keep every observed data point in the payload. A first series can be the primary reference, with comparisons following in the same order as the explanation.

For OHLC data use candlestick. Pass one candle per period in chronological order, retain the original open, high, low and close, and include currency or units on the value axis. Never derive candles from closing prices alone.
