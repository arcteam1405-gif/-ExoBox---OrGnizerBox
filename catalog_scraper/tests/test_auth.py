"""Login-form parsing and session detection."""

from __future__ import annotations

import pytest

from catalog_scraper.auth import FatalLoginError, parse_login_form
from catalog_scraper.http import HttpClient
from conftest import fixture

BASE = "https://www.behnegar.top"


def test_form_fields_and_hidden_token():
    form = parse_login_form(fixture("f2m-login-synthetic.html"), BASE + "/profile/")
    assert form.username_field == "username"
    assert form.password_field == "password"
    assert form.captcha_field == "challenge_captcha"
    assert form.submit_field == "submit"
    assert form.submit_value == "a1b2c3d4e5"
    assert form.fields["_wpnonce"] == "9f2c1b7a8e"
    assert form.captcha_image_url.startswith(BASE + "/captcha.php")


def test_missing_form_is_fatal():
    with pytest.raises(FatalLoginError):
        parse_login_form("<html><body>no form here</body></html>", BASE + "/profile/")


def test_real_profile_page_is_not_a_login_form():
    assert HttpClient.is_login_form(fixture("f2m-login.html")) is False
