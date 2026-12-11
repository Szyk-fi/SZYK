# panel_shot: render a Slint panel to a PNG on any machine

The full simulator (`slint_home_live`) needs a GPU window and more memory than
the cloud box has. This tiny separate crate renders one panel (today: the DJ
panel, with made-up deck data) with Slint's software renderer, so a panel can
be looked at without launching the simulator.

    cd tools/panel_shot
    cargo run --release -- out.png 1920 1080 w 0 0
    #                        file  W    H   w|p bank deck

`w`/`p` = wide/portrait layout, `bank` 0..4 = MIX BEAT LOOP CURVE LIBRARY.
Change `ui.slint` to import another panel. It is not part of the main
workspace (own `[workspace]`), so `cargo test` of ROVE ignores it.
