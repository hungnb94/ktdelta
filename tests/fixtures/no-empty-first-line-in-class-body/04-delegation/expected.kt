class Foo(
    bar: Bar,
) : Bar by bar {
    var a = 1
        private set
}

object Baz : Bar by bar {
    val b = 2
}

val qux =
    object : Bar by bar {
        val c = 3
    }
