fun f(x: Any) {
    when {
        a != null && a.b?.c
            == D.e.f
        -> {
            g()
        }

        else -> {
            h()
        }
    }
    when (x) {
        1,
        2,
        -> {
            g()
        }

        3, 4 -> {
            g()
        }

        is String,
        -> {
            g()
        }

        !is Int,
        -> {
            g()
        }

        in first..last,
        -> {
            g()
        }

        is Long if x == limit
        -> {
            g()
        }

        // before the arrow
        5, // trailing
        // on its own line
        -> {
            g()
        }

        else
        -> {
            h()
        }
    }
}
