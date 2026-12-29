fun foo(a: Int) =
    when (a) {
        1 -> {
            bar(
                a,
            )
        }

        else -> {
            baz(
                a,
                a,
            )
        }
    }
