fun a() {
    foo { // note
    }
    foo { x ->
        // note
        bar(x)
    }
    foo {
        bar(it) // note
    }
    foo {
        bar(it) // b
    }
    foo {
        bar(it)

        // tail
    }
    foo { x ->
        // only
    }
    foo { x ->
        // c
        x
    }
    foo {
        // note
        val y = 1
        y
    }
    foo {
        /** doc */
        val y = 1
    }
    foo { x, y ->
        // note

        // more
        bar(x)
    }
    val z =
        foo {
            // note
            bar(it) // tail
        }
    foo { // n
        bar()
    }
    when (x) {
        1 -> { // note
            bar()
        }
    }
}
