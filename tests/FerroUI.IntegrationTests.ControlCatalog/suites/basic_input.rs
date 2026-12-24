//! Suite 2: Basic Input Controls — Buttons, ButtonSpinner, CheckBox, ColorPicker, ComboBox,
//! NumberBox, NumericUpDown, RadioButton, RadioButtons, RatingControl, Slider, ToggleSwitch.

use crate::runner::SuiteContext;
use ferroui_automation::prelude::*;

pub fn run(ctx: &mut SuiteContext<'_>) {
    ctx.run_case("basic_input", "buttons_click_toggle_and_modes", |c| {
        c.navigate("Buttons")?;
        let before = c.step("Read initial ClickStatus", |s| {
            let info = s.find(by::id("ClickStatus")).resolve()?;
            Ok(info.text.unwrap_or_default())
        })?;

        c.step("Click #DemoButton twice", |s| {
            let _ = s.find(by::id("DemoButton")).click()?;
            let _ = s.find(by::id("DemoButton")).click()?;
            Ok(())
        })?;

        let after = c.step("Verify #ClickStatus updated", |s| {
            let info = s.find(by::id("ClickStatus")).resolve()?;
            Ok(info.text.unwrap_or_default())
        })?;
        if after == before {
            return Err(AutomationError::assertion(format!(
                "expected #ClickStatus to change after clicking #DemoButton, remained {before:?}"
            )));
        }

        c.step("Toggle #DemoToggle on and off", |s| {
            let _ = s.find(by::id("DemoToggle")).toggle()?;
            s.find(by::id("DemoToggle")).expect().is_checked(true)?;
            let _ = s.find(by::id("DemoToggle")).toggle()?;
            s.find(by::id("DemoToggle")).expect().is_checked(false)?;
            Ok(())
        })?;

        let _ = c
            .session
            .find(by::id("DemoButton"))
            .annotate("Clicked 2x", Rgba::GREEN);
        let _ = c
            .session
            .find(by::id("ClickStatus"))
            .annotate(&after, Rgba::BLUE);
        c.capture_and_verify(Some("10_buttons_verified"), "Buttons interactive test", 6)?;
        c.record_video_frame("Buttons: Click + Toggle", 350);
        Ok(())
    });

    ctx.run_case("basic_input", "checkbox_two_and_three_state", |c| {
        c.navigate("CheckBox")?;
        c.step("Toggle #ReloadCheckBox through both states", |s| {
            let initial = s
                .find(by::id("ReloadCheckBox"))
                .resolve()?
                .checked
                .unwrap_or(false);
            let _ = s.find(by::id("ReloadCheckBox")).toggle()?;
            s.find(by::id("ReloadCheckBox"))
                .expect()
                .is_checked(!initial)?;
            let _ = s.find(by::id("ReloadCheckBox")).click()?;
            s.find(by::id("ReloadCheckBox"))
                .expect()
                .is_checked(initial)?;
            Ok(())
        })?;

        c.step("Cycle three-state CheckBox", |s| {
            if let Some(el) = s
                .find(by::type_name("CheckBox").and(by::contains("Three State: Unchecked")))
                .try_first()?
            {
                let _ = s
                    .find(by::type_name("CheckBox").and(by::contains("Three State: Unchecked")))
                    .toggle()?;
                let _ = el;
            }
            Ok(())
        })?;

        let _ = c
            .session
            .find(by::id("ReloadCheckBox"))
            .annotate("Toggled via Pattern + Click", Rgba::GREEN);
        c.capture_and_verify(Some("11_checkbox_verified"), "CheckBox test", 5)?;
        c.record_video_frame("CheckBox: 2-State & 3-State", 300);
        Ok(())
    });

    ctx.run_case("basic_input", "toggle_switch_states", |c| {
        c.navigate("ToggleSwitch")?;
        c.step("Toggle first ToggleSwitch", |s| {
            let sw = s.find(by::type_name("ToggleSwitch")).resolve()?;
            let initial = sw.checked.unwrap_or(false);
            let _ = s.find(by::type_name("ToggleSwitch")).toggle()?;
            s.find(by::type_name("ToggleSwitch"))
                .expect()
                .is_checked(!initial)?;
            let _ = s.find(by::type_name("ToggleSwitch")).toggle()?;
            Ok(())
        })?;
        c.capture_and_verify(Some("12_toggleswitch"), "ToggleSwitch verified", 5)?;
        c.record_video_frame("ToggleSwitch Toggled", 300);
        Ok(())
    });

    ctx.run_case("basic_input", "slider_range_drag_and_keyboard", |c| {
        c.navigate("Slider")?;
        c.step("Set #CustomTickedSlider range value to 40", |s| {
            let _ = s.find(by::id("CustomTickedSlider")).set_range_value(40.0)?;
            s.find(by::id("CustomTickedSlider"))
                .expect()
                .has_range_value(40.0, 1.5)?;
            Ok(())
        })?;

        c.step("Drag and keyboard-step #CustomTickedSlider", |s| {
            let el = s.find(by::id("CustomTickedSlider")).resolve()?;
            let y = el.bounds.center().y;
            let from = PointF::new(el.bounds.x + el.bounds.width * 0.4, y);
            let to = PointF::new(el.bounds.x + el.bounds.width * 0.78, y);
            s.mouse().drag(from, to, 8).perform()?;
            let _ = s.find(by::id("CustomTickedSlider")).press("Right")?;
            Ok(())
        })?;

        let _ = c
            .session
            .find(by::id("CustomTickedSlider"))
            .annotate("Range + Drag + Key", Rgba::CYAN);
        c.capture_and_verify(Some("13_slider_verified"), "Slider verified", 6)?;
        c.record_video_frame("Slider: Range + Drag", 300);
        Ok(())
    });

    ctx.run_case("basic_input", "combobox_expand_select_collapse", |c| {
        c.navigate("ComboBox")?;
        c.step("Expand and collapse first ComboBox", |s| {
            let _ = s.find(by::type_name("ComboBox")).expand()?;
            let _ = s.pump_frame();
            s.keyboard().press("Down").press("Enter").perform()?;
            let _ = s.find(by::type_name("ComboBox")).collapse();
            Ok(())
        })?;
        c.capture_and_verify(Some("14_combobox"), "ComboBox verified", 6)?;
        Ok(())
    });

    ctx.run_case("basic_input", "numberbox_and_rating_control", |c| {
        c.navigate("NumberBox")?;
        c.step("Interact with #Configurable NumberBox", |s| {
            let _ = s.find(by::id("Expression")).toggle()?;
            let _ = s.find(by::id("Expression")).toggle()?;
            let _ = s.find(by::id("Configurable")).click()?;
            s.keyboard().press("Up").press("PageUp").perform()?;
            Ok(())
        })?;
        c.capture_and_verify(Some("15_numberbox"), "NumberBox verified", 5)?;

        c.navigate("RatingControl")?;
        c.step("Interact with #Configurable RatingControl", |s| {
            let _ = s.find(by::id("Configurable")).click()?;
            let _ = s.find(by::id("Max")).set_range_value(7.0)?;
            Ok(())
        })?;
        c.capture_and_verify(Some("16_ratingcontrol"), "RatingControl verified", 5)?;
        c.record_video_frame("NumberBox & RatingControl", 300);
        Ok(())
    });

    ctx.run_case("basic_input", "radio_spinner_numeric_colorpicker", |c| {
        for page in [
            "RadioButton",
            "RadioButtons",
            "ButtonSpinner",
            "NumericUpDown",
            "ColorPicker",
        ] {
            c.navigate(page)?;
            c.step(&format!("Exercise interactive controls on {page}"), |s| {
                if let Some(radio) = s.find(by::type_name("RadioButton")).try_first()? {
                    if radio.visible && radio.enabled && !radio.bounds.is_empty() {
                        let _ = s.mouse().click_at(radio.bounds.center().x, radio.bounds.center().y).perform();
                    }
                } else if let Some(btn) = s.find(by::type_name("RepeatButton")).try_first()? {
                    if btn.visible && btn.enabled && !btn.bounds.is_empty() {
                        let _ = s.mouse().click_at(btn.bounds.center().x, btn.bounds.center().y).perform();
                    }
                }
                Ok(())
            })?;
            c.capture_and_verify(None, page, 4)?;
        }
        c.capture_and_verify(Some("17_colorpicker"), "ColorPicker verified", 8)?;
        c.record_video_frame("ColorPicker & Basic Inputs", 300);
        Ok(())
    });
}
