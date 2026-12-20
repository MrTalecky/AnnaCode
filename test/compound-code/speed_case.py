from click.testing import CliRunner
from naval import cli

def test_speed():
    runner = CliRunner()
    help_text = runner.invoke(cli, ['ship','move','--help'])
    assert help_text.exit_code == 0
    assert '[default: 10]' in help_text.output
    for args, speed in [([],10), (['--speed','19'],19)]:
        result = runner.invoke(cli,['ship','move','Anna','1','2',*args])
        assert result.exit_code == 0
        assert result.output.rstrip().endswith(f'with speed {speed}')
