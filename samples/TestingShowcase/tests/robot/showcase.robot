*** Settings ***
Documentation     Robot Framework E2E suite driving FerroUI's TestingShowcase
...               through `ferroui-auto serve` (W3C WebDriver Classic + Appium 2/3).
...
...               Start the server first:
...                 ferroui-auto serve --port 4723 --app target/debug/testing-showcase --headless
...
...               Then run:
...                 robot --outputdir target/robot-results samples/TestingShowcase/tests/robot/showcase.robot
Library           SeleniumLibrary

*** Variables ***
${WEBDRIVER_URL}    http://127.0.0.1:4723

*** Test Cases ***
Drive TestingShowcase Controls With Standard WebDriver Keywords
    Open Browser    about:blank    chrome    remote_url=${WEBDRIVER_URL}
    Title Should Be    FerroUI Testing Showcase

    Click Element    css:[data-testid="IncrementBtn"]
    Click Element    css:[data-testid="IncrementBtn"]
    Element Text Should Be    css:[data-testid="CounterText"]    Count: 2

    Input Text    css:[data-testid="NameInput"]    Robot
    Element Text Should Be    css:[data-testid="GreetingText"]    Hello, Robot!

    Element Should Be Disabled    css:[data-testid="DisabledBtn"]
    Click Element    css:[data-testid="AgreeCheck"]
    Capture Page Screenshot    showcase-robot.png

    [Teardown]    Close Browser
